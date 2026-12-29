//! Check each stage of the nightly benchmark, including missing results.
use super::super::{BoxError, Outcome};
use crate::game_score::stages::Stages;
use clap::Args;
use std::{fs, path::PathBuf};

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// The directory with one directory per stage, `game-stage-<stage>` (the stage job's artifact),
    /// each holding that job's `outcome.json`.
    #[arg(long, default_value = "reports/game-stages")]
    pub(crate) directory: PathBuf,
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

pub(crate) type Outcomes = Vec<(String, Option<Outcome>)>;

pub(crate) fn read(options: Options) -> Result<Outcomes, BoxError> {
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
    Ok(outcomes)
}

pub fn run(options: Options) -> Result<(), BoxError> {
    let faults = faults(&read(options)?);
    if faults.is_empty() {
        Ok(())
    } else {
        Err(faults.join("; ").into())
    }
}

#[cfg(test)]
#[path = "tests/join.rs"]
mod tests;
