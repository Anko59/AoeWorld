//! Numbered workstream destinations and comment filing.
use super::{AGENT_LABEL, Issue, Placement, Result, Target, duplicate_index};
use serde::Deserialize;
use std::path::Path;

const CONFIG: &str = "gates/issues.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    pub(super) game_review: u64,
    pub(super) other_review: u64,
    pub(super) nightly: u64,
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
        if [
            config.game_review,
            config.other_review,
            config.nightly,
            config.dev_ci,
        ]
        .contains(&0)
        {
            return Err(format!("{CONFIG}: issue numbers must be positive").into());
        }
        if config.goals.values().any(|goal| *goal == 0) {
            return Err(format!("{CONFIG}: goal numbers must be positive").into());
        }
        if config.game_review == config.other_review {
            return Err(format!("{CONFIG}: review destinations must differ").into());
        }
        Ok(config)
    }

    /// The Goal of `area` (`make issue` and the flaky-test report file under it).
    pub(super) fn goal(&self, area: &str) -> Result<u64> {
        self.goals.get(area).copied().ok_or_else(|| {
            format!("{CONFIG}: no Goal for area {area}: add `parent: #N` (a Story or Goal)").into()
        })
    }

    pub(super) fn review(&self, path: &str) -> u64 {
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
            self.game_review
        } else {
            self.other_review
        }
    }
}

/// The open issue a new one would duplicate: the one with the same flaky `key` marker, or
/// else the one with the same title fingerprint.
pub(super) fn existing(issues: &[Issue], title: &str, key: Option<&str>) -> Option<usize> {
    match key {
        // An older report has no marker: its exact title finds it.
        Some(key) => issues
            .iter()
            .position(|i| i.flaky.as_deref() == Some(key) && i.has_label(AGENT_LABEL))
            .or_else(|| {
                issues
                    .iter()
                    .position(|i| i.flaky.is_none() && i.title == title && i.has_label(AGENT_LABEL))
            }),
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

#[derive(Deserialize)]
struct Snapshot {
    state: String,
}

pub(super) fn warn(number: u64, error: &dyn std::fmt::Display) {
    eprintln!("warning: could not file follow-ups in #{number} ({error}); file them by hand");
}

pub(super) fn comment(root: &Path, number: u64, body: &str) {
    let result = (|| -> Result<()> {
        let target = Target::direct(root)?;
        let number_text = number.to_string();
        let state: Snapshot = serde_json::from_str(&target.gh(
            root,
            &["issue", "view", &number_text, "--json", "state"],
            None,
        )?)?;
        if state.state != "OPEN" {
            return Err(format!("{CONFIG}: configured issue #{number} is {}", state.state).into());
        }
        target.gh(
            root,
            &["issue", "comment", &number_text, "--body-file", "-"],
            Some(body.as_bytes()),
        )?;
        Ok(())
    })();
    match result {
        Ok(()) => println!("filed follow-ups in #{number}"),
        Err(error) => warn(number, &error),
    }
}

#[cfg(test)]
#[path = "tests/routing.rs"]
mod tests;
