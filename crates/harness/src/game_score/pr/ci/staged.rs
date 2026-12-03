//! One stage of the nightly benchmark game, played alone by a `game-stage` job of CI (#1109,
//! step 6): the stage's list names the map, and its scenario and its content join the key, so a
//! list of another night is another game state and is never compared with this one.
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
        })
    }

    /// What the key hashes in place of the map: the map, the scenario and the list.
    pub(crate) fn keyed_map(&self) -> String {
        format!("{}/{}/{}", self.map_hash, self.scenario, self.list_hash)
    }
}
