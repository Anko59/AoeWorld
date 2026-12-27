//! The war: one victim at a time, fought with a mass of Knights. They ride down soldiers in the
//! open, then Town Center, war buildings and Villagers, because only those keep a realm alive.
//! A lost fight is left early: Knights outrun nearly everything that beats them.
mod campaign;
mod command;
mod defence;
mod explore;
mod navy;
mod orders;
mod scout;
mod victim;

use super::Ai;
use aoe_sdk::{BuildingKind, EntityId, TileCoord, Unit, UnitKind, rules};
use std::collections::{BTreeMap, BTreeSet};

/// Tiles from the middle of a Town Center or Castle that its arrows cover, with room to spare.
const ARROWS: i32 = 10;
/// Units in one group order.
const CHUNK: usize = 40;

#[derive(Clone, Copy)]
struct Profile {
    line: UnitKind,
    range: u8,
    siege: bool,
    naval: bool,
    worth: f64,
}

#[derive(Default)]
pub(super) struct War {
    front: BTreeSet<EntityId>,
    victim: Option<u64>,
    target: Option<EntityId>,
    launches: u32,
    retreat_until: u64,
    /// Realms that beat a wave: until when another victim is preferred.
    feared: BTreeMap<u64, u64>,
    /// When a building that keeps the victim alive was last known.
    heart: u64,
    /// Where each soldier was last sent, and when.
    sent: BTreeMap<EntityId, (TileCoord, u64)>,
    swept: BTreeMap<TileCoord, u64>,
    /// Enemy Villagers: where and when last seen.
    prey: BTreeMap<EntityId, (TileCoord, u64, u64)>,
    scout_goal: Option<(TileCoord, u64)>,
    /// The soldier who scouts in the dead Scout's place.
    spy: Option<EntityId>,
    looking: u8,
    advance: Option<(EntityId, i64, u64)>,
    gathering_since: Option<u64>,
    scouts: BTreeMap<EntityId, Option<(TileCoord, u64)>>,
    scout_focus: usize,
    fleet_goal: Option<(EntityId, u64)>,
    entering: BTreeMap<EntityId, u64>,
    raid_until: u64,
    profiles: BTreeMap<u16, Profile>,
    /// What the front does now.
    mood: &'static str,
}

/// How a group walks: join (fight on the way), advance (leave fighters alone), flee.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pace {
    Join,
    Advance,
    Flee,
}

fn harmless(kind: BuildingKind) -> bool {
    kind.is_wall()
        || kind.is_gate()
        || matches!(
            kind,
            BuildingKind::Farm | BuildingKind::Road | BuildingKind::Bridge | BuildingKind::FishTrap
        )
}

/// A realm lives as long as it can train somebody.
fn trains(kind: BuildingKind) -> bool {
    matches!(
        kind,
        BuildingKind::TownCenter
            | BuildingKind::Barracks
            | BuildingKind::ArcheryRange
            | BuildingKind::Stable
            | BuildingKind::SiegeWorkshop
            | BuildingKind::Castle
            | BuildingKind::Monastery
            | BuildingKind::Market
            | BuildingKind::Dock
    )
}

fn fort(kind: BuildingKind) -> bool {
    matches!(
        kind,
        BuildingKind::TownCenter
            | BuildingKind::Castle
            | BuildingKind::GuardTower
            | BuildingKind::Keep
    )
}

fn mean(units: &[Unit]) -> TileCoord {
    let n = units.len().max(1) as i64;
    let (x, y) = units.iter().fold((0_i64, 0_i64), |(x, y), u| {
        (x + i64::from(u.tile().x), y + i64::from(u.tile().y))
    });
    TileCoord::new((x / n) as i32, (y / n) as i32)
}

impl Ai {
    /// The public tables are searched on every question, so the answers are kept.
    fn profile(&mut self, kind: UnitKind) -> Profile {
        *self.war.profiles.entry(kind as u16).or_insert_with(|| {
            let p = rules::unit_profile(kind);
            let cost = rules::unit_cost(kind);
            let price = cost.food + cost.wood + cost.gold;
            let mut worth = if price > 0 {
                f64::from(price) / 70.0
            } else {
                1.0
            };
            // Against Knights: spears count for more than they cost, siege for less.
            if rules::unit_counter_bonus(kind, UnitKind::Knight) > 5 {
                worth *= 1.5;
            }
            if p.siege {
                worth *= 0.3;
            }
            Profile {
                line: p.line,
                range: p.range,
                siege: p.siege,
                naval: p.naval,
                worth,
            }
        })
    }

    fn worth(&mut self, units: &[Unit]) -> f64 {
        units
            .iter()
            .map(|u| self.profile(u.kind()).worth * (0.3 + 0.7 * f64::from(u.health())))
            .sum()
    }
}
