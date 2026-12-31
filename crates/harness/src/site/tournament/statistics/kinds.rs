//! Plain names, groups and base prices of what the games count. Prices are those of the public
//! combat table: a civilisation's own units have a name here and no price.
use super::input::Game;
use aoe_core::{BuildingKind, TrainingSite, UnitKind};
use aoe_simulation::UNIT_COMBAT;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Kind {
    pub(super) name: String,
    /// `land`, `siege`, `ship`, `manager`, `villager` or `building`.
    pub(super) group: &'static str,
    /// Whether only some civilisations have it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) own: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) cost: Option<u32>,
}

const MANAGERS: [&str; 16] = [
    "Steward",
    "Vassal",
    "Governor",
    "Captain",
    "General",
    "Abbot",
    "Ranger",
    "Chancellor",
    "Marshal",
    "Admiral",
    "HighAdmiral",
    "Spymaster",
    "HighChaplain",
    "MasterOfCoin",
    "Merchant",
    "Pioneer",
];
const SIEGE: [&str; 12] = [
    "Mangonel",
    "Onager",
    "SiegeOnager",
    "BatteringRam",
    "CappedRam",
    "SiegeRam",
    "Scorpion",
    "HeavyScorpion",
    "BombardCannon",
    "Trebuchet",
    "TrebuchetUnpacked",
    "Petard",
];

fn entry(kind: UnitKind) -> Option<&'static str> {
    let (name, _, _) = aoe_core::unit_roster!(entry kind)?;
    Some(name)
}

/// The units an upgrade turns into one another, the first one first. "Elite", "Heavy" and their
/// short forms say it by themselves.
const LINES: [&[&str]; 14] = [
    &[
        "Militia",
        "Man-at-Arms",
        "Long Swordsman",
        "Two-Handed Swordsman",
        "Champion",
        "Legionary",
    ],
    &["Spearman", "Pikeman", "Halberdier"],
    &["Archer", "Crossbowman", "Arbalester"],
    &["Skirmisher", "Imperial Skirmisher"],
    &["Scout Cavalry", "Light Cavalry", "Hussar", "Winged Hussar"],
    &["Knight", "Cavalier", "Paladin"],
    &["Camel Rider", "Imperial Camel Rider", "Camel Scout"],
    &["Battering Ram", "Capped Ram", "Siege Ram"],
    &["Mangonel", "Onager", "Siege Onager"],
    &["Trebuchet", "Trebuchet (unpacked)"],
    &["Bombard Cannon", "Houfnice"],
    &["Galley", "War Galley", "Galleon"],
    &["Fire Galley", "Fire Ship", "Fast Fire Ship"],
    &["Demolition Raft", "Demolition Ship"],
];

/// The name of the first unit of this one's upgrade line.
fn first_of_line(name: &str) -> &str {
    let short = ["Elite ", "Heavy ", "E ", "H "]
        .iter()
        .find_map(|rank| name.strip_prefix(rank))
        .unwrap_or(name);
    LINES
        .iter()
        .find(|line| line.contains(&name) || line.contains(&short))
        .map_or(short, |line| line[0])
}

fn price(unit: UnitKind) -> Option<u32> {
    UNIT_COMBAT
        .iter()
        .find(|row| row.kind == unit)
        .and_then(|row| row.training)
        .map(|t| t.cost.food + t.cost.wood + t.cost.gold + t.cost.stone)
        .filter(|&cost| cost > 0)
}

/// "LumberCamp" as "Lumber Camp".
pub(super) fn words(key: &str) -> String {
    let mut out = String::new();
    for (i, c) in key.chars().enumerate() {
        if i > 0 && c.is_ascii_uppercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Every kind seen so far, each once.
#[derive(Debug, Default)]
pub(super) struct Kinds {
    pub(super) list: Vec<Kind>,
    index: BTreeMap<String, usize>,
    roster: BTreeMap<String, UnitKind>,
}

impl Kinds {
    pub(super) fn new() -> Self {
        let roster = UnitKind::ALL.iter().map(|k| (k.actor_key(), *k)).collect();
        Self {
            roster,
            ..Self::default()
        }
    }

    /// The number of the first unit of `at`'s upgrade line. An upgrade changes the units a realm
    /// already has, so only the whole line can be set against what was spent on it.
    pub(super) fn line(&mut self, at: usize) -> usize {
        let name = first_of_line(&self.list[at].name).to_owned();
        if let Some(found) = self.list.iter().position(|kind| kind.name == name) {
            return found;
        }
        // Only its upgrades were counted.
        let first = self
            .roster
            .iter()
            .find(|(_, unit)| entry(**unit) == Some(name.as_str()))
            .map(|(key, &unit)| (key.clone(), price(unit)));
        let mut kind = self.list[at].clone();
        kind.name = name;
        if let Some((key, cost)) = first {
            kind.cost = cost;
            self.index.insert(key, self.list.len());
        }
        self.list.push(kind);
        self.list.len() - 1
    }

    /// The number of a key of `game`'s (`Archer`, `Longbowman`, `Castle`).
    pub(super) fn of(&mut self, key: &str, game: &Game) -> usize {
        if let Some(&at) = self.index.get(key) {
            return at;
        }
        let kind = self.describe(key, game);
        self.index.insert(key.to_owned(), self.list.len());
        self.list.push(kind);
        self.list.len() - 1
    }

    fn describe(&self, key: &str, game: &Game) -> Kind {
        let plain = |name: String, group, own| Kind {
            name,
            group,
            own,
            cost: None,
        };
        let Some(&unit) = self.roster.get(key) else {
            return if game.own.contains(key) {
                let group = if game.own_ships.contains(key) {
                    "ship"
                } else {
                    "land"
                };
                plain(words(key), group, true)
            } else {
                plain(words(key), "building", false)
            };
        };
        let group = if key == "Villager" {
            "villager"
        } else if MANAGERS.contains(&key) {
            "manager"
        } else if SIEGE.contains(&key) {
            "siege"
        } else if unit.is_naval() {
            "ship"
        } else {
            "land"
        };
        let cost = price(unit);
        let name = entry(unit).map_or_else(|| words(key), str::to_owned);
        Kind {
            name,
            group,
            own: false,
            cost,
        }
    }
}
