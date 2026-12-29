//! `make game-score-ci`: one `game-stage` job of CI. It plays this commit from one stage of the
//! nightly benchmark game against the pull request's merge base (a build and a run of the base only
//! when no run of `dev` has played the same game state, see `reference`), writes its part of the
//! game section for `game-score-join`, and on a push to `dev` leaves the entry of its game state
//! for pull requests to compare with. The stage list and its map come from the Actions cache that
//! the nightly game fills: without them the part says the game was not played and the job passes.
//!
//! Informational. The job fails only on a fault: the game crashed, or two runs of one game played
//! different games. A number that moved never fails it. Everything around the game (the reference,
//! the comment) is soft: a failure there is one line in the log.
mod by_function;
mod cost_range;
pub(crate) mod join;
mod limits;
mod reference;
pub(super) mod seeds;
pub(crate) mod staged;

use super::{
    BoxError, Outcome, Plan, Request, cache, execute, git, home, real::Real, spread::Spread,
};
use crate::game_score::profile::FunctionCost;
use crate::perf_comment::blocks::{GAME_BEGIN, GAME_END};
use clap::Args;
use serde::Deserialize;
use serde_json::Value;
use std::{
    fmt::Write as _,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// The ref whose merge base with HEAD the commit is compared with. Omitted: `AOE_BASE_SHA` (a
    /// pull request's base), else the merge base with `origin/dev`; a dev push uses the last green push as its base.
    #[arg(long)]
    base: Option<String>,
    /// Where the section, the summary and the entry for pull requests are written.
    #[arg(long, default_value = "reports/game-score")]
    out: PathBuf,
    /// The directory that holds the map package of the stage lists.
    #[arg(long)]
    package_directory: Option<PathBuf>,
    /// The stage of the nightly benchmark game to play (`early`, `middle`, `late`), from the lists
    /// of `--stage-directory`; `game-score-join` writes the comment.
    #[arg(long)]
    stage: String,
    #[arg(long, default_value = ".cache/benchmark/stages")]
    stage_directory: PathBuf,
}

/// What the workflow tells: the event, the pull request, the base, the run.
#[derive(Debug, Default, PartialEq)]
struct Context {
    event: String,
    branch: String,
    pull_request: Option<u64>,
    base_sha: Option<String>,
    run_id: Option<u64>,
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

impl Context {
    fn from_environment() -> Self {
        Self {
            event: variable("GITHUB_EVENT_NAME").unwrap_or_default(),
            branch: variable("GITHUB_REF_NAME").unwrap_or_default(),
            pull_request: variable("AOE_PR_NUMBER").and_then(|number| number.parse().ok()),
            base_sha: variable("AOE_BASE_SHA"),
            run_id: variable("GITHUB_RUN_ID").and_then(|id| id.parse().ok()),
        }
    }

    /// A push to `dev` or `main`: the game state it plays is the reference of the pull requests
    /// that follow. Dev also compares with the last green push.
    fn is_reference(&self) -> bool {
        self.event == "push" && (self.branch == "dev" || self.branch == "main")
    }

    /// The ref the commit is compared with.
    fn base(&self, given: Option<&str>) -> Option<String> {
        if let Some(given) = given {
            return Some(given.to_owned());
        }
        if self.is_reference() {
            return self.base_sha.clone();
        }
        Some(
            self.base_sha
                .clone()
                .unwrap_or_else(|| "origin/dev".to_owned()),
        )
    }

    fn run_link(&self, repository: &str) -> Option<String> {
        let id = self.run_id?;
        Some(format!(
            "[run {id}](https://github.com/{repository}/actions/runs/{id})"
        ))
    }
}

/// The section when the game could not be played: one sentence, and the job passes.
fn unavailable(link: Option<&str>, reason: &str) -> String {
    let job = link.map_or_else(String::new, |link| format!(" of {link}"));
    format!(
        "{GAME_BEGIN}\n### Real-map games\n\nThe real-map games{job}: **not played**, \
         so there are no game numbers for this change ({reason}).\n{GAME_END}\n"
    )
}

/// A symbol or path in a GitHub Markdown table.
fn code_cell(value: &str) -> String {
    let escaped = value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('|', "&#124;")
        .replace('`', "&#96;");
    format!("<code>{escaped}</code>")
}

/// The tested revision's per-function costs, one table per profiled window.
pub(in crate::game_score) fn function_summary(report: &Value) -> String {
    let mut text = String::new();
    for scenario in report["scenarios"].as_array().into_iter().flatten() {
        let stage = scenario["id"].as_str().unwrap_or("stage");
        for window in scenario["windows"].as_array().into_iter().flatten() {
            let Ok(functions): Result<Vec<FunctionCost>, _> =
                Deserialize::deserialize(&window["cost"]["counted"]["functions"])
            else {
                continue;
            };
            if functions.is_empty() {
                continue;
            }
            if text.is_empty() {
                text.push_str("### Instruction profile by function\n\n");
            }
            let name = window["id"].as_str().unwrap_or("window");
            let first = window["from_tick"].as_u64().unwrap_or_default() + 1;
            let _ = writeln!(text, "#### {stage} / {name} (first tick {first})\n");
            text.push_str(
                "| Function | Source file | Instructions per tick |\n| --- | --- | ---: |\n",
            );
            for cost in functions {
                let _ = writeln!(
                    text,
                    "| {} | {} | {} |",
                    code_cell(&cost.name),
                    code_cell(&cost.file),
                    cost.instructions,
                );
            }
            text.push('\n');
        }
    }
    text
}

/// The stage section, terminal table and any function profiles in the job summary.
fn write_summary(outcome: &Outcome, functions: &str) {
    let Some(path) = variable("GITHUB_STEP_SUMMARY") else {
        return;
    };
    let text = format!(
        "{}\n<details><summary>As the terminal prints it</summary>\n\n```text\n{}```\n\n</details>\n\n{functions}",
        outcome.section, outcome.terminal
    );
    if let Ok(mut file) = fs::OpenOptions::new().append(true).open(path) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// Tells the workflow which artifact holds the entry of this commit's game state.
fn write_output(artifact: &str) {
    let Some(path) = variable("GITHUB_OUTPUT") else {
        return;
    };
    if let Ok(mut file) = fs::OpenOptions::new().append(true).open(path) {
        let _ = writeln!(file, "artifact={artifact}");
    }
}

/// The reference of the game state `key`, from `dev`'s artifacts into the results cache, when there is
/// one (of the commit `revision` alone, when it is given). A failed look is a miss.
pub(super) fn find(
    root: &Path,
    repository: &str,
    (key, revision): (&str, Option<&str>),
    results: &Path,
) -> bool {
    let gh = |arguments: &[&str]| crate::ship::gh(root, arguments);
    match reference::fetch(&gh, repository, (key, revision), results) {
        Ok(found) => found,
        Err(error) => {
            eprintln!(
                "game score: no reference for {} ({error})",
                &key[..12.min(key.len())]
            );
            false
        }
    }
}

pub fn run(options: Options) -> Result<(), BoxError> {
    let root = PathBuf::from(git(Path::new("."), &["rev-parse", "--show-toplevel"])?);
    let context = Context::from_environment();
    // The workflow names the repository; by hand, origin does when it is a GitHub URL. Without one
    // there is no reference to look for, no run to link and no description to read.
    let repository =
        variable("GITHUB_REPOSITORY").or_else(|| crate::ship::git::origin_repository(&root).ok());
    let link = repository
        .as_deref()
        .and_then(|repository| context.run_link(repository));
    fs::create_dir_all(&options.out)?;
    let base = context.base(options.base.as_deref());
    let description = repository
        .as_deref()
        .map_or_else(String::new, |repository| {
            pull_request_text(&root, repository, &context).unwrap_or_default()
        });
    // Asked before the keys: a game counted by phase is another entry than one that was not.
    let staged = staged::Staged::read(&root.join(&options.stage_directory), &options.stage).map(
        |mut stage| {
            stage.asked = staged::asked(
                &description,
                variable("AOE_COUNT_STAGES").as_deref(),
                &options.stage,
            );
            stage
        },
    );
    let planned = match &staged {
        Ok(stage) => super::plan(
            &root,
            &Request {
                base: base.as_deref(),
                description: None,
                package_directory: options.package_directory.as_deref(),
                map_hash: None,
                stage: Some(stage),
            },
        )?,
        Err(reason) => Plan::Skip(format!("{}: {reason}", staged::UNAVAILABLE)),
    };
    let mut functions = String::new();
    let outcome = match planned {
        Plan::Skip(reason) => {
            eprintln!("game score: {reason}");
            let why = if reason.starts_with(staged::UNAVAILABLE) {
                "the Actions cache holds no stage list of the nightly benchmark game yet"
            } else if reason.contains("no map package in") {
                "the Actions cache holds no map of the nightly benchmark game yet"
            } else {
                &reason
            };
            Outcome {
                ran: false,
                summary: format!("informational: not played ({why})")
                    .chars()
                    .take(140)
                    .collect(),
                section: unavailable(link.as_deref(), why),
                ..Outcome::default()
            }
        }
        Plan::Run(mut run) => {
            run.run_link = link.clone();
            // A pull request is checked out as GitHub's merge of its branch into its base: the
            // commit readers know is the second parent. The keys were computed from the merge.
            if context.event == "pull_request"
                && let Ok(head) = git(&root, &["rev-parse", "--verify", "HEAD^2"])
            {
                run.head = head;
            }
            run.description = description;
            let results = home::results(&run.home);
            let have = |key: &str| cache::load(&results, key).is_some();
            let look = |key: &str| {
                repository
                    .as_deref()
                    .is_some_and(|repository| find(&root, repository, (key, None), &results))
            };
            let known = have(&run.branch_key) || look(&run.branch_key);
            if let Some(base_key) = run.base_key.as_deref()
                && !have(base_key)
            {
                look(base_key);
            }
            // A stage is judged with the spread the night measured on its very list, if any.
            let (spread, line) = match &run.stage {
                Some(stage) => Spread::committed()?.with_stage(
                    &stage
                        .directory
                        .join(crate::game_score::stages::spread::FILE),
                    &stage.scenario,
                    &stage.list_hash,
                ),
                None => (Spread::committed()?.clone(), String::new()),
            };
            if !line.is_empty() {
                run.notes.push(line);
            }
            let real = Real {
                repository: repository.clone(),
                ..Real::CI
            };
            let mut outcome = execute(&run, &real, &spread)?;
            if let Some(entry) = cache::load(&results, &run.branch_key) {
                if outcome.fault.is_none() {
                    outcome.fault =
                        limit_faults(&root, repository.as_deref(), &options.stage, &entry.report);
                }
                if run.stage.as_ref().is_some_and(|stage| stage.asked) {
                    functions = function_summary(&entry.report);
                    let base = run.base_key.as_deref();
                    if let Some(base) = base.and_then(|key| cache::load(&results, key)) {
                        eprint!("{}", by_function::changes(&base.report, &entry.report));
                    }
                }
                // The entry a push to `dev` leaves is the one it played itself, not one it found.
                if context.is_reference() && (!known || !outcome.regressions.is_empty()) {
                    let mut artifact = serde_json::to_value(&entry)?;
                    artifact["revision"] = run.head.clone().into();
                    artifact["drops"] = outcome.drops().into();
                    fs::write(
                        options.out.join(reference::FILE),
                        serde_json::to_vec(&artifact)?,
                    )?;
                    write_output(&reference::artifact_name(&run.branch_key));
                }
            }
            outcome
        }
    };
    fs::write(options.out.join("section.md"), &outcome.section)?;
    fs::write(
        options.out.join("summary.txt"),
        format!("{}\n", outcome.summary),
    )?;
    fs::write(
        options.out.join("outcome.json"),
        serde_json::to_string(&outcome)? + "\n",
    )?;
    if outcome.ran {
        eprint!("{}", outcome.terminal);
    }
    eprintln!("game score: {}", outcome.summary);
    write_summary(&outcome, &functions);
    // The section is one part of the game section: `game-score-join` writes the comment.
    match outcome.fault {
        Some(fault) => Err(fault.into()),
        None => Ok(()),
    }
}

/// The limits of the stage's scenario that this commit crosses, or that stand without seven days
/// of still `dev` numbers (`limits`): one fault for all of them, or `None`.
fn limit_faults(
    root: &Path,
    repository: Option<&str>,
    stage: &str,
    report: &serde_json::Value,
) -> Option<String> {
    let bounds = limits::of(&format!("stage-{stage}"));
    if bounds.is_empty() {
        return None;
    }
    let mut faults = limits::crossed(report, &bounds);
    let history = match repository.map(|repository| reference::history(root, repository)) {
        Some(Ok(entries)) => entries,
        Some(Err(error)) => {
            faults.push(format!(
                "dev's reports, which a limit stands on, could not be read: {error}"
            ));
            Vec::new()
        }
        None => {
            faults.push(
                "no repository to read dev's reports from, which a limit stands on".to_owned(),
            );
            Vec::new()
        }
    };
    let history: Vec<(u64, serde_json::Value)> = history
        .into_iter()
        .map(|entry| (entry.stored_at, entry.report))
        .collect();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    match Spread::committed() {
        Ok(spread) => faults.extend(
            bounds
                .iter()
                .filter_map(|bound| limits::earned(bound, &history, spread, now).err()),
        ),
        Err(error) => faults.push(error.to_string()),
    }
    (!faults.is_empty()).then(|| faults.join("; "))
}

/// The description of the pull request: its `game-score:` lines explain the moves that were meant.
/// The stage can proceed without it. The PR join needs it when key rows got worse.
fn pull_request_text(root: &Path, repository: &str, context: &Context) -> Result<String, BoxError> {
    let Some(number) = context.pull_request else {
        return Ok(String::new());
    };
    crate::ship::gh(
        root,
        &[
            "api",
            &format!("repos/{repository}/pulls/{number}"),
            "--jq",
            ".body // \"\"",
        ],
    )
    .map_err(|error| {
        format!("cannot read PR #{number} for game-score explanations: {error}").into()
    })
}

#[cfg(test)]
#[path = "tests/faults.rs"]
mod faults;
#[cfg(test)]
#[path = "tests/ci.rs"]
mod tests;
