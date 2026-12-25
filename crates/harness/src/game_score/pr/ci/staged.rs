//! One stage of the nightly benchmark game, played by a `game-stage` job of CI, which plays one or
//! two (#1109, step 6): the stage's list names the map, and its scenario and its content join the
//! key, so a list of another night is another game state and is never compared with this one.
use crate::game_score::stages::Stored;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// The start of the reason a stage job plays nothing: no list of its stage.
pub(crate) const UNAVAILABLE: &str = "stage lists unavailable";

/// The stage a run plays.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Staged {
    /// The scenario that plays it (`stage-early`, …).
    pub scenario: String,
    /// The directory of the lists, which every child reads.
    pub directory: PathBuf,
    /// The map the list was played on.
    pub map_hash: String,
    /// The hash of the list's file.
    pub list_hash: String,
    /// Counted on request (`asked`), with phase and function costs from a line-table build.
    pub asked: bool,
}

/// The line of a pull request description that asks for counts by phase on some stages
/// (#1109 step 12b): `game-score-count: middle late`. Its own prefix: `game-score:` lines explain a
/// move and would read this as a broken declaration.
pub(crate) const ASK: &str = "game-score-count:";

/// Whether `stage` is counted on request: named by `AOE_COUNT_STAGES` (the daily run on `dev`,
/// comma-separated) or by a line of the pull request description.
pub(crate) fn asked(description: &str, environment: Option<&str>, stage: &str) -> bool {
    let named = |text: &str| {
        text.split(|c: char| c == ',' || c.is_whitespace())
            .any(|word| word == stage)
    };
    environment.is_some_and(named)
        || description
            .lines()
            .filter_map(|line| line.split_once(ASK).map(|(_, stages)| stages))
            .any(named)
}

impl Staged {
    /// The stage `stage` (`early`, …) from `directory`; the reason in one line when there is no
    /// list or it does not parse.
    pub(crate) fn read(directory: &Path, stage: &str) -> Result<Self, String> {
        let path = directory.join(format!("{stage}.json"));
        let bytes = fs::read(&path).map_err(|error| {
            format!(
                "no list of the {stage} stage at {} ({error})",
                path.display()
            )
        })?;
        let stored: Stored = serde_json::from_slice(&bytes)
            .map_err(|error| format!("the list {} does not parse ({error})", path.display()))?;
        Ok(Self {
            scenario: format!("stage-{stage}"),
            directory: directory.to_owned(),
            map_hash: stored.package_hash,
            list_hash: blake3::hash(&bytes).to_hex().to_string(),
            asked: false,
        })
    }

    /// What the key hashes in place of the map: the map, the scenario and the list, and whether
    /// it is counted by phase (a build with line tables, another entry).
    pub(crate) fn keyed_map(&self) -> String {
        let phases = if self.asked { "/phases" } else { "" };
        format!(
            "{}/{}/{}{phases}",
            self.map_hash, self.scenario, self.list_hash
        )
    }
}
