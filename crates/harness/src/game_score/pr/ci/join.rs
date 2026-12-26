//! `make game-score-join`: the `game-score` job of CI after its `game-stage` jobs (#1109, step 6).
//! Each stage job plays one stage of the nightly benchmark game against the merge base and leaves
//! its outcome (`game-score-ci --stage`); this joins them, in the order of
//! `gates/benchmark/stages.json`, into the one game section of the performance comment. It fails
//! when a stage found a fault (a crash, or two runs of one game that differ) or left no outcome,
//! or the live PR description leaves a key regression unexplained.
use super::super::{BoxError, Outcome, declare};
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
const HEADING: &str = "### Real-map games";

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
        "{GAME_BEGIN}\n{HEADING}\n\nThe stages of the nightly benchmark game: each lays its list \
         on its map, lets the AIs settle, then measures this commit against its merge \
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

/// Read once, only on PRs with a regression. Rerunning the join reuses the measured stages.
fn explanations(
    outcomes: &[(String, Option<Outcome>)],
    description: impl FnOnce() -> Result<String, BoxError>,
) -> Result<String, BoxError> {
    let mut rows = outcomes
        .iter()
        .filter_map(|(_, outcome)| outcome.as_ref())
        .flat_map(|outcome| &outcome.regressions)
        .peekable();
    if rows.peek().is_none() {
        return Ok(String::new());
    }
    let (declared, _) = declare::parse(&description()?);
    Ok(rows
        .filter(|row| !declared.iter().any(|d| d.covers(row)))
        .map(declare::Declaration::line)
        .collect::<Vec<_>>()
        .join("\n"))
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
    let mut parts: Vec<String> = stages
        .stages
        .iter()
        .zip(&outcomes)
        .map(|(stage, (_, outcome))| part(&stage.id, stage.tick, outcome.as_ref()))
        .collect();
    let mut faults = faults(&outcomes);
    let context = super::Context::from_environment();
    if let Some(number) = context.pull_request {
        // From the stages alone, before the messages below join them; it stands above them all.
        let stages: Vec<(&str, &str)> = outcomes
            .iter()
            .zip(&parts)
            .map(|((stage, _), part)| (stage.as_str(), part.as_str()))
            .collect();
        let repository = super::variable("GITHUB_REPOSITORY");
        let head =
            super::cost_range::of_pull_request(&root, repository.as_deref(), number, &stages);
        match explanations(&outcomes, || {
            let repo = super::variable("GITHUB_REPOSITORY").ok_or("missing GITHUB_REPOSITORY")?;
            super::pull_request_text(&root, &repo, &context)
        }) {
            Ok(lines) if !lines.is_empty() => {
                let message = format!(
                    "Fix these key regressions or explain each in the PR description and rerun game-score.\n\n```text\n{lines}\n```"
                );
                parts.insert(0, message.clone());
                faults.push(message);
            }
            Err(error) => faults.push(error.to_string()),
            Ok(_)
                if outcomes
                    .iter()
                    .any(|(_, o)| o.as_ref().is_some_and(|o| !o.regressions.is_empty())) =>
            {
                parts.insert(0, "The current PR description explains every key regression. Stage details reflect the description when measured.".into());
            }
            Ok(_) => {}
        }
        parts.insert(0, head);
    }
    let section = section(&parts);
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
