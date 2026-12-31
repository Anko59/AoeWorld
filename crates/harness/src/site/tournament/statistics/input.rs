//! The collector's summaries (`ai/league/stats`), one file a game. Numbers and public names only:
//! what is not read here never reaches the site.
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub(super) type Counts = BTreeMap<String, u64>;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Map {
    pub(super) name: String,
    pub(super) package: Option<String>,
    pub(super) cut: Option<[u32; 4]>,
    pub(super) water: bool,
}

impl Map {
    /// The name of its land picture, as the collector writes it.
    pub(super) fn key(&self) -> Option<String> {
        let [x, y, w, h] = self.cut?;
        let package: String = self.package.as_deref()?.chars().take(8).collect();
        Some(format!("{package}-{x}-{y}-{w}-{h}"))
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Seat {
    pub(super) ai: String,
    pub(super) civ: Option<String>,
    pub(super) place: u32,
    pub(super) out: Option<f64>,
    pub(super) ages: [Option<u32>; 3],
    pub(super) army: u64,
    /// Soldiers, and those only its civilisation brings, added over the minutes.
    pub(super) soldier_minutes: u64,
    pub(super) own_minutes: u64,
    pub(super) start: Option<[i32; 2]>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Manager {
    pub(super) made: u64,
    pub(super) lost: u64,
    /// Minutes, all of them together.
    pub(super) lived: u64,
    /// The minute each realm that had one got its first.
    pub(super) first: Vec<u64>,
    /// Those trained, not given at the start, and the realms that trained any.
    pub(super) trained: u64,
    pub(super) trainers: u64,
    pub(super) orders: Counts,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Events {
    /// Kind, then the first minute of five.
    pub(super) trained: BTreeMap<String, Counts>,
    pub(super) lost: Counts,
    /// `killer>victim`.
    pub(super) duels: Counts,
    pub(super) monks: Counts,
    pub(super) razed: Counts,
    pub(super) changed: Counts,
    pub(super) towns: Counts,
    pub(super) first_research: Counts,
    /// Minute, then what the Villagers were doing.
    pub(super) tasks: BTreeMap<String, Counts>,
    /// Minute, then living realms, their food, wood, gold, stone and what they delivered.
    pub(super) realms: BTreeMap<String, [u64; 6]>,
    /// Minute, then living realms and what they delivered of food, wood, gold and stone.
    pub(super) delivered: BTreeMap<String, [u64; 5]>,
    /// Minute, then the resource and the Villagers on it.
    pub(super) gathers: BTreeMap<String, Counts>,
    pub(super) managers: BTreeMap<String, Manager>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Game {
    pub(super) id: String,
    pub(super) finished: String,
    pub(super) stage: String,
    pub(super) purpose: String,
    /// The build of the game that played it, where known.
    pub(super) engine: Option<String>,
    pub(super) map: Map,
    pub(super) seed: u64,
    pub(super) from_minute: u32,
    pub(super) minutes: f64,
    pub(super) won: bool,
    /// The seat that led at minute 30.
    pub(super) lead: Option<usize>,
    pub(super) alive: Vec<u32>,
    pub(super) at: Vec<u32>,
    pub(super) census: Vec<Counts>,
    pub(super) kills: Vec<u64>,
    pub(super) hour_kills: Option<u64>,
    pub(super) seats: Vec<Seat>,
    pub(super) events: Option<Events>,
    /// The kinds in it that only a civilisation brings, and the ships among them.
    pub(super) own: BTreeSet<String>,
    pub(super) own_ships: BTreeSet<String>,
}

impl Game {
    pub(super) fn ranked(&self) -> bool {
        self.stage == "ffa20" && self.purpose == "league" && !self.seats.is_empty()
    }

    pub(super) fn civilised(&self) -> bool {
        self.seats.iter().any(|seat| seat.civ.is_some())
    }

    pub(super) fn day(&self) -> &str {
        self.finished.get(..10).unwrap_or_default()
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Land {
    pub(super) name: String,
    pub(super) cut: [u32; 4],
    pub(super) water: Vec<String>,
}

/// The ranked games, oldest first. A file that cannot be read is left out.
pub(super) fn games(folder: &Path) -> Vec<Game> {
    let mut found: Vec<Game> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "json").then_some(())?;
            serde_json::from_slice::<Game>(&fs::read(path).ok()?).ok()
        })
        .filter(Game::ranked)
        .collect();
    found.sort_by(|a, b| (&a.finished, &a.id).cmp(&(&b.finished, &b.id)));
    found
}

pub(super) fn land(folder: &Path, key: &str) -> Option<Land> {
    serde_json::from_slice(&fs::read(folder.join("maps").join(format!("{key}.json"))).ok()?).ok()
}
