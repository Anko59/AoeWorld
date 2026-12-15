//! Where harness reports land in the planning tree, and filing them there.
use super::{Issue, Placement, Result, Target, duplicate_index};
use serde::Deserialize;
use std::path::Path;

const CONFIG: &str = "gates/issues.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    /// The tracking issue of CI on dev, edited in place (`dev_ci`).
    pub(super) dev_ci: u64,
    /// The Goal an issue of each Area hangs under when its filer names no parent.
    pub(super) goals: std::collections::BTreeMap<String, u64>,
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
        if config.goals.values().any(|goal| *goal == 0) {
            return Err(format!("{CONFIG}: goal numbers must be positive").into());
        }
        Ok(config)
    }

    /// The Goal of `area` (`make issue` and the flaky-test report file under it).
    pub(super) fn goal(&self, area: &str) -> Result<u64> {
        self.goals.get(area).copied().ok_or_else(|| {
            format!("{CONFIG}: no Goal for area {area}: add `parent: #N` (a Story or Goal)").into()
        })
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

/// Every issue is filed in the planning tree (docs/planning.md#filing): a
/// type (Task unless the document says), a parent (the Goal of its `area:`
/// when the document names none, except for a Goal) and the fields it gave.
pub(super) fn in_tree(config: &Config, mut placement: Placement) -> Result<Placement> {
    let kind = placement
        .kind
        .get_or_insert_with(|| "Task".to_owned())
        .clone();
    if placement.parent.is_none() && kind != "Goal" {
        let area = placement
            .fields
            .iter()
            .find(|(field, _)| field == "Area")
            .map(|(_, area)| area.as_str())
            .ok_or(
                "an issue hangs under a Story or Goal: add `parent: #N`, or `area:` for its Goal",
            )?;
        placement.parent = Some(config.goal(area)?);
    }
    Ok(placement)
}

pub(super) fn warn(what: &str, error: &dyn std::fmt::Display) {
    eprintln!("warning: could not file {what} ({error}); file it by hand with `make issue`");
}

pub(super) fn task_placement(config: &Config, area: &str, source: &str) -> Result<Placement> {
    Ok(Placement {
        kind: Some("Task".to_owned()),
        parent: Some(config.goal(area)?),
        fields: [("Area", area), ("Source", source), ("Priority", "P2")]
            .map(|(field, value)| (field.to_owned(), value.to_owned()))
            .to_vec(),
        status: Some("Backlog".to_owned()),
    })
}

/// Files a harness report as a Task in the planning tree: under the Goal of `area`
/// (`gates/issues.json`), Source `source`, Priority P2, Backlog. A report with the same title
/// that is still open gets a comment instead of a second issue.
pub(super) fn task(
    root: &Path,
    config: &Config,
    (area, source): (&str, &str),
    title: &str,
    body: &str,
) {
    let result = (|| -> Result<String> {
        let placement = task_placement(config, area, source)?;
        // An open Task of the same title (a pull request shipped again, a rerun night) gets
        // these findings as a comment.
        let (outcome, _) = Target::load(root)?.file_in_tree(
            root,
            (title, &[super::AGENT_LABEL.to_owned()], body, body),
            &placement,
            None,
        )?;
        Ok(outcome)
    })();
    match result {
        Ok(outcome) => println!("filed {title}: {outcome}"),
        Err(error) => warn(title, &error),
    }
}

#[cfg(test)]
#[path = "tests/routing.rs"]
mod tests;
