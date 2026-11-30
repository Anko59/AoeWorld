//! `make game-score-join`: the `game-score` job of CI after its `game-stage` jobs (#1109, step 6).
//! Each stage job plays one stage of the nightly benchmark game against the merge base and leaves
//! its outcome (`game-score-ci --stage`); this joins them, in the order of
//! `gates/benchmark/stages.json`, into the one game section of the performance comment. It fails
//! when a stage found a fault (a crash, or two runs of one game that differ) or left no outcome,
//! never on a number that moved.
use super::super::{BoxError, Outcome};
use crate::game_score::stages::Stages;
use crate::perf_comment::blocks::{GAME_BEGIN, GAME_END};
use clap::Args;
use std::{fs, path::PathBuf};

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// The directory with one directory per stage, `game-stage-<stage>` (the stage job's artifact),
    /// each holding that job's `outcome.json`.
    #[arg(long, default_value = "reports/game-stages")]
    directory: PathBuf,
    /// Where the joined section and summary are written.
    #[arg(long, default_value = "reports/game-score")]
    out: PathBuf,
}

/// The heading every stage job's section opens with, which the join replaces by the stage's.
const HEADING: &str = "### Real-map games (informational)";

/// The part of one stage: its job's section without the markers, under the stage's heading.
pub(super) fn part(stage: &str, tick: u64, outcome: Option<&Outcome>) -> String {
    let heading = format!("#### The {stage} stage (game tick {tick})");
    let Some(outcome) = outcome else {
        return format!(
            "{heading}\n\nThe job of this stage left no outcome: it failed or was cancelled first."
        );
    };
    let body = outcome
        .section
        .replace(GAME_BEGIN, "")
        .replace(GAME_END, "")
        .replacen(HEADING, &heading, 1);
    let body = body.trim();
    if body.starts_with(&heading) {
        body.to_owned()
    } else {
        format!("{heading}\n\n{body}")
    }
}

/// The game section of the comment: the stages' parts, in order.
pub(super) fn section(parts: &[String]) -> String {
    format!(
        "{GAME_BEGIN}\n{HEADING}\n\nOne job per stage of the nightly benchmark game: each lays the \
         stage's list on its map, lets the AIs settle, then measures this commit against its merge \
         base ([stages](https://github.com/Anko59/AoeWorld/blob/dev/docs/scale/benchmark-stages.md)).\n\n{}\n{GAME_END}\n",
        parts.join("\n\n")
    )
}

/// The faults of the stages, one line each: a stage's own fault, or no outcome at all.
pub(super) fn faults(outcomes: &[(String, Option<Outcome>)]) -> Vec<String> {
    outcomes
        .iter()
        .filter_map(|(stage, outcome)| match outcome {
            None => Some(format!("{stage}: the stage job left no outcome")),
            Some(outcome) => outcome
                .fault
                .as_ref()
                .map(|fault| format!("{stage}: {fault}")),
        })
        .collect()
}

pub fn run(options: Options) -> Result<(), BoxError> {
    let root = PathBuf::from(super::super::git(
        std::path::Path::new("."),
        &["rev-parse", "--show-toplevel"],
    )?);
    let stages = Stages::read(&root)?;
    let outcomes: Vec<(String, Option<Outcome>)> = stages
        .stages
        .iter()
        .map(|stage| {
            let path = options
                .directory
                .join(format!("game-stage-{}", stage.id))
                .join("outcome.json");
            let outcome = fs::read_to_string(path)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok());
            (stage.id.clone(), outcome)
        })
        .collect();
    let parts: Vec<String> = stages
        .stages
        .iter()
        .zip(&outcomes)
        .map(|(stage, (_, outcome))| part(&stage.id, stage.tick, outcome.as_ref()))
        .collect();
    let section = section(&parts);
    let faults = faults(&outcomes);
    fs::create_dir_all(&options.out)?;
    fs::write(options.out.join("section.md"), &section)?;
    eprintln!("{section}");
    if let Err(error) = crate::perf_comment::publish_game(&root, &section) {
        eprintln!("game score: the comment was not written ({error})");
    }
    if faults.is_empty() {
        Ok(())
    } else {
        Err(faults.join("; ").into())
    }
}

#[cfg(test)]
#[path = "tests/join.rs"]
mod tests;
