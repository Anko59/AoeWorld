//! `make game-score-ci`: the `game-score` job of CI. It plays this commit on the real map against
//! the pull request's merge base (a build and a run of the base only when no run of `dev` has
//! played the same game state, see `reference`), writes the result as the game section of the
//! performance comment, and on a push to `dev` leaves the entry of its game state for pull requests
//! to compare with. The map comes from the Actions cache (`game-map-restore`): without it the
//! section says "map unavailable" and the job passes.
//!
//! Informational. The job fails only on a fault: the game crashed, or two runs of one game played
//! different games. A number that moved never fails it. Everything around the game (the reference,
//! the comment) is soft: a failure there is one line in the log.
pub(crate) mod join;
mod reference;
pub(crate) mod staged;

use super::{
    BoxError, Outcome, Plan, Request, cache, execute, git, home, real::Real, spread::Spread,
};
use crate::perf_comment::blocks::{GAME_BEGIN, GAME_END};
use clap::Args;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// The ref whose merge base with HEAD the commit is compared with. Omitted: `AOE_BASE_SHA` (a
    /// pull request's base), else the merge base with `origin/dev`; a push to `dev` compares with
    /// nothing, it is the reference.
    #[arg(long)]
    base: Option<String>,
    /// Where the section, the summary and the entry for pull requests are written.
    #[arg(long, default_value = "reports/game-score")]
    out: PathBuf,
    /// The directory that holds the map package. Omitted: the one CI restores from its cache.
    #[arg(long)]
    package_directory: Option<PathBuf>,
    /// Play this stage of the nightly benchmark game alone (`early`, `middle`, `late`) from the
    /// lists of `--stage-directory`, and leave the comment to `game-score-join`.
    #[arg(long)]
    stage: Option<String>,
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
    /// The map package was made by exactly this checkout's generator code (`game-map-restore`).
    map_exact: Option<bool>,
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
            map_exact: variable("AOE_MAP_EXACT").map(|exact| exact == "true"),
            run_id: variable("GITHUB_RUN_ID").and_then(|id| id.parse().ok()),
        }
    }

    /// A push to `dev` or `main`: the game state it plays is the reference of the pull requests
    /// that follow, so there is nothing to compare it with.
    fn is_reference(&self) -> bool {
        self.event == "push" && (self.branch == "dev" || self.branch == "main")
    }

    /// The ref the commit is compared with.
    fn base(&self, given: Option<&str>) -> Option<String> {
        if let Some(given) = given {
            return Some(given.to_owned());
        }
        if self.is_reference() {
            return None;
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

/// The section when there is no map: one sentence, and the job passes.
fn unavailable(link: Option<&str>, reason: &str) -> String {
    let job = link.map_or_else(String::new, |link| format!(" of {link}"));
    format!(
        "{GAME_BEGIN}\n### Real-map games (informational)\n\nThe real-map games{job}: **map unavailable**. \
         The game was not played, so there are no game numbers for this change ({reason}).\n{GAME_END}\n"
    )
}

/// One line of the log and the job summary, markdown: the section and the table as text.
fn write_summary(outcome: &Outcome) {
    let Some(path) = variable("GITHUB_STEP_SUMMARY") else {
        return;
    };
    let text = format!(
        "{}\n<details><summary>As the terminal prints it</summary>\n\n```text\n{}```\n\n</details>\n",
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

/// The reference of this game state, from `dev`'s artifacts into the results cache, when there is
/// one. A failed look is a miss.
fn find(root: &Path, repository: &str, key: &str, results: &Path) -> bool {
    match reference::fetch(root, repository, key, results) {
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
    let staged = options
        .stage
        .as_deref()
        .map(|stage| staged::Staged::read(&root.join(&options.stage_directory), stage))
        .transpose();
    let request = |stage| Request {
        base: base.as_deref(),
        description: None,
        package_directory: options.package_directory.as_deref(),
        map_hash: None,
        stage,
    };
    let planned = match &staged {
        Ok(stage) => super::plan(&root, &request(stage.as_ref()))?,
        Err(reason) => Plan::Skip(format!("{}: {reason}", staged::UNAVAILABLE)),
    };
    let outcome = match planned {
        Plan::Skip(reason) => {
            eprintln!("game score: {reason}");
            let why = if reason.starts_with(staged::UNAVAILABLE) {
                "the Actions cache holds no stage list of the nightly benchmark game yet"
            } else if reason.contains("no map package in") {
                "the Actions cache holds no package of the owner's map; docs/geodata/workflow.md \
                 says how to seed it"
            } else {
                &reason
            };
            Outcome {
                ran: false,
                summary: format!("informational: map unavailable ({why})")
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
            run.description = repository
                .as_deref()
                .map_or_else(String::new, |repository| {
                    pull_request_text(&root, repository, &context)
                });
            if context.map_exact == Some(false) {
                run.notes.push(
                    "the map is the package of dev's generator: this branch changes how the map is \
                     generated, so it may not read it"
                        .to_owned(),
                );
            }
            let results = home::results(&run.home);
            let have = |key: &str| cache::load(&results, key).is_some();
            let look = |key: &str| {
                repository
                    .as_deref()
                    .is_some_and(|repository| find(&root, repository, key, &results))
            };
            let known = have(&run.branch_key) || look(&run.branch_key);
            if let Some(base_key) = run.base_key.as_deref()
                && !have(base_key)
            {
                look(base_key);
            }
            let outcome = execute(&run, &Real::CI, Spread::committed()?)?;
            // The entry a push to `dev` leaves is the one it played itself, not one it found.
            if context.is_reference()
                && !known
                && let Some(entry) = cache::load(&results, &run.branch_key)
            {
                fs::write(
                    options.out.join(reference::FILE),
                    serde_json::to_vec(&entry)?,
                )?;
                write_output(&reference::artifact_name(&run.branch_key));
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
    write_summary(&outcome);
    // A stage job's section is one part of the game section: `game-score-join` writes the comment.
    if options.stage.is_none()
        && let Err(error) = crate::perf_comment::publish_game(&root, &outcome.section)
    {
        eprintln!("game score: the comment was not written ({error})");
    }
    match outcome.fault {
        Some(fault) if !(outcome.crashed && context.map_exact == Some(false)) => Err(fault.into()),
        _ => Ok(()),
    }
}

/// The description of the pull request: its `game-score:` lines explain the moves that were meant.
/// Empty when there is no pull request or GitHub does not answer.
fn pull_request_text(root: &Path, repository: &str, context: &Context) -> String {
    let Some(number) = context.pull_request else {
        return String::new();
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
    .unwrap_or_default()
}

#[cfg(test)]
#[path = "tests/faults.rs"]
mod faults;
#[cfg(test)]
#[path = "tests/ci.rs"]
mod tests;
