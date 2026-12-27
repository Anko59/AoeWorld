//! The tide: up to four hosts of foot, each on its own victim. Whoever is trained near a host
//! walks straight to it, nobody waits for a wave.
mod campaign;
mod combat;
mod home;
mod intel;
mod moves;
mod muster;
mod scout;
mod seek;
mod victim;

use aoe_sdk::{BuildingKind as B, EntityId, TileCoord, Unit, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

/// Units in one group order.
const CHUNK: usize = 40;
const HOSTS: usize = 4;

#[derive(Clone, Copy)]
pub struct Profile {
    pub line: UnitKind,
    pub siege: bool,
    pub naval: bool,
    pub ranged: bool,
    /// Spearmen are the answer to it.
    pub rider: bool,
    pub worth: f64,
}

/// One marching army.
#[derive(Default)]
struct Host {
    front: BTreeSet<EntityId>,
    victim: Option<u64>,
    target: Option<EntityId>,
    /// When a building that keeps the victim alive was last known.
    heart: u64,
    /// The target, the best distance to it so far, and since when.
    anchor: Option<(EntityId, i64, u64)>,
    /// Until when it breaks any building close by.
    storm: u64,
    /// Since when it waits for stragglers, and until when it no longer does.
    waiting: Option<u64>,
    hurry: u64,
    place: Option<TileCoord>,
    spot: usize,
    best: i64,
    since: u64,
    /// Until when the whole host walks home and refuses reinforcements.
    rally: u64,
    /// Strength at the previous measure, and when it was taken.
    measure: (f64, u64),
}

#[derive(Default)]
pub struct War {
    hosts: [Host; HOSTS],
    launches: u32,
    retreat_until: u64,
    /// Realms that beat or stopped a host: until when another victim is preferred.
    feared: BTreeMap<u64, u64>,
    sent: BTreeMap<EntityId, (TileCoord, u64)>,
    swept: BTreeMap<TileCoord, u64>,
    /// The rider who looks for enemies; never part of the army.
    pub spy: Option<EntityId>,
    /// Our people has no rams at all.
    pub ramless: bool,
    scout_goal: Option<(TileCoord, u64)>,
    /// This civilisation's scout takes no AutoScout: how far he has walked round the town.
    pub no_auto: bool,
    circled: usize,
    /// Soldiers who look for the last enemies one by one, with goal and patience.
    seekers: BTreeMap<EntityId, (TileCoord, u64)>,
    /// The farthest place where an enemy unit was met while no building is known.
    trail: Option<(TileCoord, u64)>,
    /// Enemy Villagers seen lately: whose, where and when.
    prey: BTreeMap<EntityId, (u64, TileCoord, u64)>,
    /// Enemy soldiers seen lately: whose, when, worth, kind.
    foes: BTreeMap<EntityId, (u64, u64, f64, UnitKind)>,
    /// Riders stay in memory longer: spears take time to gather.
    riders: BTreeMap<EntityId, u64>,
    /// The last raid on a town: how strong, where, when. The view is not always at home.
    alarm: Option<(f64, TileCoord, u64)>,
    profiles: BTreeMap<u16, Profile>,
    looking: usize,
    /// Where the walk to unseen country ended, and that country: places for bridges.
    shores: Vec<(TileCoord, TileCoord)>,
}

impl War {
    /// How strong the raid on our land is right now.
    pub fn alarm_now(&self, now: u64, hz: u64) -> f64 {
        self.alarm
            .filter(|(_, _, at)| now < at + 20 * hz)
            .map_or(0.0, |a| a.0)
    }

    /// Where the biggest host of at least `size` men stands.
    pub fn spearhead(&self, size: usize) -> Option<TileCoord> {
        self.hosts
            .iter()
            .filter(|h| h.front.len() >= size && h.victim.is_some())
            .max_by_key(|h| h.front.len())
            .and_then(|h| h.place)
    }
}

/// What the reserve knows about the raid it faces.
struct Odds {
    alarm: Option<TileCoord>,
    guard: f64,
    danger: f64,
}

/// What a host's decision is made from.
struct Marching<'a> {
    others: &'a [u64],
    front: &'a [Unit],
    enemies: &'a [Unit],
    advanced: bool,
}

fn harmless(kind: B) -> bool {
    kind.is_wall() || kind.is_gate() || matches!(kind, B::Farm | B::Road | B::Bridge | B::FishTrap)
}

fn fort(kind: B) -> bool {
    matches!(
        kind,
        B::TownCenter | B::Castle | B::WatchTower | B::GuardTower | B::Keep
    )
}

/// Where an enemy may live: opposite home first, then round the map at the same distance from
/// its middle, then everywhere.
fn search_spots((w, h): (i32, i32), home: TileCoord) -> Vec<TileCoord> {
    let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    let (dx, dy) = (f64::from(home.x) - cx, f64::from(home.y) - cy);
    let mut spots = Vec::new();
    for turns in [4, 2, 6, 3, 5, 1, 7] {
        let a = f64::from(turns) * std::f64::consts::FRAC_PI_4;
        spots.push(TileCoord::new(
            ((cx + dx * a.cos() - dy * a.sin()) as i32).clamp(6, w - 7),
            ((cy + dx * a.sin() + dy * a.cos()) as i32).clamp(6, h - 7),
        ));
    }
    spots.push(TileCoord::new(w / 2, h / 2));
    for y in 0..5 {
        for x in 0..5 {
            let x = if y % 2 == 0 { x } else { 4 - x };
            spots.push(TileCoord::new((2 * x + 1) * w / 10, (2 * y + 1) * h / 10));
        }
    }
    spots
}

fn mean(units: &[Unit]) -> TileCoord {
    let n = units.len().max(1) as i64;
    let (x, y) = units.iter().fold((0_i64, 0_i64), |(x, y), u| {
        (x + i64::from(u.tile().x), y + i64::from(u.tile().y))
    });
    TileCoord::new((x / n) as i32, (y / n) as i32)
}
