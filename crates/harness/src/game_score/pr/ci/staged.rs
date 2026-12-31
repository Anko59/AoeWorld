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
    /// The catalogue the list names civilisations of: it opens with that one alone.
    pub named: Option<String>,
}

/// The private catalogue, where `make night-catalogue` puts it, in a checkout.
const CATALOGUE: &str = "local-assets/civilisations.json";
/// Only a checkout that reads named lists has it.
const PIN: &str = "gates/benchmark/civilisations.blake3";

/// The daily run asks for phase and function counts on these stages.
pub(crate) fn asked(environment: Option<&str>, stage: &str) -> bool {
    environment.is_some_and(|text| text.split(',').any(|name| name.trim() == stage))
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
            named: stored.list.civilisations.map(|named| named.catalogue),
        })
    }

    /// Whether the checkout at `root` can open the list; the reason in one line when not.
    pub(crate) fn opens(&self, root: &Path) -> Result<(), String> {
        let Some(named) = &self.named else {
            return Ok(());
        };
        let held = fs::read(root.join(CATALOGUE)).map_err(|_| {
            "the stage list names civilisations and there is no catalogue here".to_owned()
        })?;
        if blake3::hash(&held).to_hex().as_str() != named {
            return Err("the stage list names another catalogue than the one here".to_owned());
        }
        Ok(())
    }

    /// The merge base plays the same list with the same catalogue: a copy in its checkout. A base
    /// from before civilisations would play them as none, so it is not compared.
    pub(crate) fn lend(&self, root: &Path, base: &Path) -> Result<(), String> {
        if self.named.is_none() {
            return Ok(());
        }
        if !base.join(PIN).is_file() {
            return Err("the merge base is older than civilisations".to_owned());
        }
        let to = base.join(CATALOGUE);
        let copied = to
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::copy(root.join(CATALOGUE), &to));
        copied
            .map(drop)
            .map_err(|error| format!("the catalogue did not reach the merge base ({error})"))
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
