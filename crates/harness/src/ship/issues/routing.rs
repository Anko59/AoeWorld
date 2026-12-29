//! Labels and duplicate detection for automated reports.
use super::{Issue, Result, Target, duplicate_index};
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

    /// The Area a review finding at `path` is filed under: game code or the rest.
    pub(super) fn review_area(path: &str) -> &'static str {
        let path = path.strip_prefix("./").unwrap_or(path);
        let game = [
            "crates/core/",
            "crates/scenario/",
            "crates/protocol/",
            "crates/geodata/",
            "crates/simulation/",
            "crates/server/",
            "crates/client/",
            "crates/rendering/",
            "crates/map/",
            "crates/assets/",
            "crates/sdk/",
            "crates/sdk-python/",
            "ai/",
            "browser/tests/",
            "web/",
        ];
        if !path.ends_with(".md")
            && !path.starts_with("web/dev/")
            // Harness tooling specs belong to delivery, not to gameplay.
            && !path.starts_with("browser/tests/tooling/")
            && !path.starts_with("browser/tests/showcase/")
            && game.iter().any(|prefix| path.starts_with(prefix))
        {
            "simulation"
        } else {
            "harness"
        }
    }
}

/// The open issue a new one would duplicate: the one with the same flaky `key` marker, or
/// else the one with the same title fingerprint.
pub(super) fn existing(issues: &[Issue], title: &str, key: Option<&str>) -> Option<usize> {
    match key {
        Some(key) => issues.iter().position(|i| i.flaky.as_deref() == Some(key)),
        None => duplicate_index(issues, title),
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
            None,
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
