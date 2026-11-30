//! The manifest of a set of game states: what the nightly long game saved, in which save format,
//! on which map, and what each state is. It sits beside the saves in the states directory (the
//! Actions cache entry), and everything that reads a state reads it first.
use super::describe::{Description, Layer};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// The file of the manifest in a states directory.
pub(crate) const FILE: &str = "manifest.json";
const SCHEMA: u32 = 1;

/// The moments of the long game a state is taken at, early to late. A scenario of the game score
/// is one moment.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Moment {
    Early,
    Middle,
    Late,
}

impl Moment {
    pub(crate) const ALL: [Self; 3] = [Self::Early, Self::Middle, Self::Late];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Early => "early",
            Self::Middle => "middle",
            Self::Late => "late",
        }
    }
}

/// What identifies the save format: a state written in one cannot be read by a build of another
/// (the game refuses a save of another version, and the snapshot inside has its own).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Format {
    pub save: u16,
    pub snapshot: u16,
}

impl Format {
    pub(crate) const fn current() -> Self {
        Self {
            save: aoe_server::SAVE_VERSION,
            snapshot: aoe_simulation::WORLD_SNAPSHOT_VERSION,
        }
    }

    pub(crate) fn tag(self) -> String {
        format!("s{}w{}", self.save, self.snapshot)
    }
}

/// What the check of the nightly job measured for a state it kept.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Check {
    /// Ticks played twice, at 1 and at 4 workers, with a hash of the world every ten.
    pub ticks: u64,
    /// Native milliseconds of 50 ticks at one worker, from the check's own run (it includes the
    /// run's census and hashing; the load of the state is not in it).
    pub fifty_ticks_ms: u64,
    /// Seconds to load the state and seat the AIs again.
    pub load_seconds: f64,
    pub final_hash: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Entry {
    pub moment: Moment,
    /// The id of the save: `<id>.save` and `<id>.json` are in the directory.
    pub id: String,
    pub bytes: u64,
    pub description: Description,
    pub check: Option<Check>,
}

/// A state the night did not keep, and why.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Dropped {
    pub moment: Moment,
    pub why: String,
}

/// One line of the long game's timeline: what the management layers had done by then.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Minute {
    pub game_minute: u64,
    pub wall_seconds: u64,
    pub units: u64,
    pub seats_alive: usize,
    pub stewards: Layer,
    pub generals: Layer,
    pub vassals: Layer,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Game {
    pub seats: usize,
    pub seed: u64,
    pub workers: usize,
    pub ticks_played: u64,
    pub wall_seconds: u64,
    /// Why the game ended before its last state: the wall-clock limit.
    pub stopped: Option<String>,
    pub timeline: Vec<Minute>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Manifest {
    pub schema: u32,
    pub format: Format,
    pub map_hash: String,
    /// `YYYY-MM-DD` (UTC), the run and the commit of the game that made the set.
    pub date: String,
    pub run: String,
    pub revision: String,
    pub game: Game,
    pub entries: Vec<Entry>,
    pub dropped: Vec<Dropped>,
}

impl Manifest {
    pub(crate) fn new(map_hash: &str, made: (&str, &str, &str), game: Game) -> Self {
        Self {
            schema: SCHEMA,
            format: Format::current(),
            map_hash: map_hash.to_owned(),
            date: made.0.to_owned(),
            run: made.1.to_owned(),
            revision: made.2.to_owned(),
            game,
            entries: Vec::new(),
            dropped: Vec::new(),
        }
    }

    pub(crate) fn entry(&self, moment: Moment) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.moment == moment)
    }

    /// The Actions cache key of the set: by map, by save format, by date and run. A pull request
    /// restores the newest set of its map by the first part of it.
    pub(crate) fn cache_key(&self) -> String {
        format!(
            "{}{}-{}-{}",
            key_prefix(&self.map_hash),
            self.format.tag(),
            self.date,
            self.run
        )
    }

    /// Bytes of all the saves of the set.
    pub(crate) fn bytes(&self) -> u64 {
        self.entries.iter().map(|entry| entry.bytes).sum()
    }

    pub(crate) fn write(&self, directory: &Path) -> Result<(), Box<dyn std::error::Error>> {
        fs::create_dir_all(directory)?;
        let partial = directory.join(format!("{FILE}.partial"));
        fs::write(&partial, serde_json::to_vec_pretty(self)?)?;
        fs::rename(&partial, directory.join(FILE))?;
        Ok(())
    }
}

/// The start of every cache key of a map's sets: what the restore step matches on.
pub(crate) fn key_prefix(map_hash: &str) -> String {
    format!("game-states-{}-", &map_hash[..8.min(map_hash.len())])
}

/// What a states directory holds, for one map and one build of the harness.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    /// No manifest: nothing was restored.
    Absent,
    /// A set this build can load; the string identifies it (a hash of its manifest).
    Usable(Box<Manifest>, String),
    /// A set this build cannot use, and why.
    Unusable(String),
}

impl Status {
    /// Reads the manifest in `directory` and decides whether this build can play it on `map_hash`.
    pub(crate) fn read(directory: &Path, map_hash: &str) -> Self {
        let Ok(bytes) = fs::read(directory.join(FILE)) else {
            return Self::Absent;
        };
        let Ok(manifest) = serde_json::from_slice::<Manifest>(&bytes) else {
            return Self::Unusable("its manifest is not readable by this build".to_owned());
        };
        let identity = blake3::hash(&bytes).to_hex()[..16].to_owned();
        if manifest.schema != SCHEMA {
            return Self::Unusable("its manifest is of another layout".to_owned());
        }
        if manifest.format != Format::current() {
            let (then, now) = (manifest.format, Format::current());
            return Self::Unusable(format!(
                "they are in save format {} (snapshot {}) and this build reads format {} (snapshot {})",
                then.save, then.snapshot, now.save, now.snapshot
            ));
        }
        if manifest.map_hash != map_hash {
            return Self::Unusable(format!(
                "they are saves of map {}, not of {}",
                &manifest.map_hash[..8.min(manifest.map_hash.len())],
                &map_hash[..8.min(map_hash.len())]
            ));
        }
        Self::Usable(Box::new(manifest), identity)
    }

    /// What the results cache keys on: which set was played, if any.
    pub(crate) fn identity(&self) -> String {
        match self {
            Self::Usable(_, identity) => identity.clone(),
            Self::Absent => "none".to_owned(),
            Self::Unusable(_) => "unusable".to_owned(),
        }
    }

    pub(crate) fn entry(&self, moment: Moment) -> Option<&Entry> {
        match self {
            Self::Usable(manifest, _) => manifest.entry(moment),
            _ => None,
        }
    }

    /// The one sentence the comment says when the state scenarios are not all played, `None` when
    /// they are.
    pub(crate) fn sentence(&self) -> Option<String> {
        match self {
            Self::Absent => Some(
                "no game states are available, so the scenarios played from the nightly long game \
                 were not played: the Actions cache holds none yet (the nightly `game-states` \
                 workflow saves them, and a hand-started run does too)"
                    .to_owned(),
            ),
            Self::Unusable(why) => Some(format!(
                "the game states of the nightly long game cannot be played by this branch ({why}): \
                 the scenarios played from them were left out until the next nightly run, or a \
                 hand-started run of the `game-states` workflow, saves them again"
            )),
            Self::Usable(manifest, _) if manifest.entries.len() < Moment::ALL.len() => {
                let missing: Vec<String> = manifest
                    .dropped
                    .iter()
                    .map(|dropped| format!("{} ({})", dropped.moment.name(), dropped.why))
                    .collect();
                Some(format!(
                    "the nightly long game kept {} of {} game states; left out: {}",
                    manifest.entries.len(),
                    Moment::ALL.len(),
                    if missing.is_empty() {
                        "the rest were never reached".to_owned()
                    } else {
                        missing.join(", ")
                    }
                ))
            }
            Self::Usable(..) => None,
        }
    }
}
