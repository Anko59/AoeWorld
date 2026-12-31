//! Play a saved nightly stage and check its workers. The last green
//! dev push supplies the base. The stage outcome also feeds the PR comment.
pub(crate) mod cost_range;
pub(crate) mod join;
mod reference;
pub(super) mod seeds;
pub(crate) mod staged;

use super::{BoxError, Outcome, Plan, cache, execute, git, home, real::Real, spread::Spread};
use crate::game_score::profile::FunctionCost;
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
    /// Where the outcome and reference are written.
    #[arg(long, default_value = "reports/game-score")]
    out: PathBuf,
    /// The directory that holds the map package of the stage lists.
    #[arg(long)]
    package_directory: Option<PathBuf>,
    /// The stage of the nightly benchmark game to play (`early`, `middle`, `late`), from the lists
    /// of `--stage-directory`.
    #[arg(long)]
    stage: String,
    #[arg(long, default_value = ".cache/benchmark/stages")]
    stage_directory: PathBuf,
}

/// What the workflow tells: the event, the base, the run.
#[derive(Debug, Default, PartialEq)]
struct Context {
    event: String,
    branch: String,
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
            base_sha: variable("AOE_BASE_SHA"),
            run_id: variable("GITHUB_RUN_ID").and_then(|id| id.parse().ok()),
        }
    }

    /// A push to `dev` or `main`: the game state it plays is a reference for later comparisons. Dev also compares with the last green push.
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
        "### Real-map games\n\nThe real-map games{job}: **not played**, \
         so there are no game numbers for this change ({reason}).\n"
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

/// The stage section and any function profiles in the job summary.
fn write_summary(outcome: &Outcome, functions: &str) {
    let Some(path) = variable("GITHUB_STEP_SUMMARY") else {
        return;
    };
    let text = format!("{}\n{functions}", outcome.section);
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
    // there is no reference to look for, no run to link.
    let repository =
        variable("GITHUB_REPOSITORY").or_else(|| crate::ship::git::origin_repository(&root).ok());
    let link = repository
        .as_deref()
        .and_then(|repository| context.run_link(repository));
    fs::create_dir_all(&options.out)?;
    let base = context.base(options.base.as_deref());
    // Asked before the keys: a game counted by phase is another entry than one that was not.
    let staged = staged::Staged::read(&root.join(&options.stage_directory), &options.stage).map(
        |mut stage| {
            stage.asked = staged::asked(variable("AOE_COUNT_STAGES").as_deref(), &options.stage);
            stage
        },
    );
    let planned = match staged {
        Ok(stage) => match stage.opens(&root) {
            Ok(()) => super::plan(
                &root,
                base.as_deref(),
                options.package_directory.as_deref(),
                stage,
            )?,
            Err(reason) => Plan::Skip(reason),
        },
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
                head: git(&root, &["rev-parse", "HEAD"])?,
                base,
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
            let results = home::results(&run.home);
            let mut lookup = |side: &str, key: &str| {
                if cache::load(&results, key).is_some() {
                    return true;
                }
                let started = std::time::Instant::now();
                let found = repository
                    .as_deref()
                    .is_some_and(|repository| find(&root, repository, (key, None), &results));
                if found {
                    run.notes.push(format!(
                        "{side}: downloaded the reference in {:.2} s",
                        started.elapsed().as_secs_f64()
                    ));
                }
                found
            };
            let known = lookup("this branch", &run.branch_key);
            if let Some(base_key) = run.base_key.as_deref() {
                lookup("merge base", base_key);
            }
            // A stage is judged with the spread the night measured on its very list, if any.
            let stage = &run.stage;
            let (spread, line) = Spread::committed()?.with_stage(
                &stage
                    .directory
                    .join(crate::game_score::stages::spread::FILE),
                &stage.scenario,
                &stage.list_hash,
            );
            if !line.is_empty() {
                run.notes.push(line);
            }
            let real = Real::new(repository.clone());
            let outcome = execute(&run, &real, &spread)?;
            if let Some(entry) = cache::load(&results, &run.branch_key) {
                if run.stage.asked {
                    functions = function_summary(&entry.report);
                }
                // The entry a push to `dev` leaves is the one it played itself, not one it found.
                if context.is_reference() && (!known || !outcome.regressions.is_empty()) {
                    let mut artifact = serde_json::to_value(&entry)?;
                    artifact["revision"] = run.head.clone().into();
                    artifact["drops"] = outcome.drops().into();
                    artifact["start"] = run.stage.list_hash.clone().into();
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
    fs::write(
        options.out.join("outcome.json"),
        serde_json::to_string(&outcome)? + "\n",
    )?;
    if outcome.ran {
        eprint!("{}", outcome.section);
    }
    eprintln!("game score: {}", outcome.summary);
    write_summary(&outcome, &functions);
    match outcome.fault {
        Some(fault) => Err(fault.into()),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "tests/faults.rs"]
mod faults;
#[cfg(test)]
#[path = "tests/ci.rs"]
mod tests;
