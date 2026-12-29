//! Which installed sound each of our cues borrows: a private file, never part of the repository.
use super::{Error, fail};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

/// Where the importer looks for the file; Git ignores the folder.
pub const PATH: &str = "local-assets/sound-names.json";
/// Its form, with invented names.
pub const EXAMPLE: &str = r#"{"voice_switch":"Example_Realm","civilisations":{"Northmen":{"game":"North","bank":"Northfolk"}},"units":{"Villager-wood":7},"cues":{"click":"Example_Click","click-build-road":{"work":7}}}"#;

/// What a cue plays: a named event, or what a unit does while it works.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Source {
    Event(String),
    Work { work: usize },
}

/// A civilisation by its name in our game and in the banks.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voice {
    pub game: String,
    pub bank: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Names {
    /// The switch by which a container chooses the voice of a civilisation.
    pub voice_switch: String,
    /// Installed names that differ from ours or from those of the banks.
    #[serde(default)]
    pub civilisations: BTreeMap<String, Voice>,
    /// Our names for installed units, such as a villager at one job.
    #[serde(default)]
    pub units: BTreeMap<String, usize>,
    /// `web/interface/sound/events.js` tries the longest matching name first.
    pub cues: BTreeMap<String, Source>,
}

impl Names {
    pub fn read(path: &Path) -> Result<Self, Error> {
        let form = |problem: String| {
            let path = path.display();
            fail(0, format!("{path} {problem}; its form is {EXAMPLE}"))
        };
        let text = std::fs::read(path).map_err(|error| form(format!("is missing ({error})")))?;
        serde_json::from_slice(&text).map_err(|error| form(format!("is not valid ({error})")))
    }

    #[must_use]
    pub fn voice(&self, installed: &str) -> Voice {
        let known = self.civilisations.get(installed).cloned();
        known.unwrap_or_else(|| Voice {
            game: installed.into(),
            bank: installed.into(),
        })
    }
}
