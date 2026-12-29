//! Labels and duplicate detection for automated reports.
use super::{Result, Target};
use serde::Deserialize;
use std::path::Path;

const CONFIG: &str = "gates/issues.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    /// The tracking issue of CI on dev, edited in place (`dev_ci`).
    pub(super) dev_ci: u64,
}

impl Config {
    pub(super) fn load(root: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(root.join(CONFIG))
            .map_err(|error| format!("{CONFIG}: {error}"))?;
        let config: Self =
            serde_json::from_str(&raw).map_err(|error| format!("{CONFIG}: {error}"))?;
        if config.dev_ci == 0 {
            return Err(format!("{CONFIG}: issue numbers must be positive").into());
        }
        Ok(config)
    }
}

pub(super) fn warn(what: &str, error: &dyn std::fmt::Display) {
    eprintln!("warning: could not file {what} ({error}); file it by hand with `make issue`");
}

pub(super) fn task(root: &Path, area: &str, title: &str, body: &str) {
    let result = Target::load(root).and_then(|target| {
        target.file(
            root,
            title,
            &["next".into(), format!("area:{area}")],
            body,
            body,
        )
    });
    match result {
        Ok(outcome) => println!("filed {title}: {outcome}"),
        Err(error) => warn(title, &error),
    }
}

#[cfg(test)]
#[path = "tests/routing.rs"]
mod tests;
