//! The nightly cadence and the commands of nightly.yml must agree.
mod workflow;

use super::registry::Registry;
use std::{error::Error, path::Path};
#[cfg(test)]
pub(crate) use workflow::job as workflow_job;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub(crate) fn verify(problems: Vec<String>) -> Result<()> {
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!("data pins failed:\n{}", problems.join("\n")).into())
}

/// The nightly cadence lists exactly the gates `nightly.yml` runs.
pub(crate) fn nightly_cadence(root: &Path) -> Result<Vec<String>> {
    Ok(workflow::nightly_cadence(
        &Registry::load(root)?,
        &read(root, workflow::NIGHTLY)?,
    ))
}

fn read(root: &Path, path: &str) -> Result<String> {
    std::fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}").into())
}
