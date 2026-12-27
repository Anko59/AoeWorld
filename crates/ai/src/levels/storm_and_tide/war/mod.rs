//! Up to five hosts, each on its own realm until nobody of it is left, fed from the nearest of
//! our bases. The starved realm falls first. Bows stand behind riders and rams, stay out of the
//! arrows of a Town Center while somebody else can break it, and every base keeps its own guard.
mod campaign;
mod command;
mod intel;
mod levy;
mod orders;
mod seek;

use super::volley::arrows;
use aoe_sdk::{BuildingKind as B, EntityId, TileCoord, Unit, UnitKind, distance_squared};
use std::collections::{BTreeMap, BTreeSet};

/// Units in one group order.
const CHUNK: usize = 40;
const HOSTS: usize = 5;
/// A host of this size is two hosts.
const SPLIT: usize = 150;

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
    /// The target, the nearest we ever were to it, and since when we get no nearer.
    anchor: Option<(EntityId, i64, u64)>,
    /// Where the host stands without breaking anything, and since when.
    halt: Option<(TileCoord, u64)>,
    /// The next leg of the road: for which goal, where to, and until when it holds.
    leg: Option<(TileCoord, TileCoord, u64)>,
    /// Until when it breaks any building close by.
    storm: u64,
    /// Since when it waits for stragglers.
    waiting: Option<u64>,
    place: Option<TileCoord>,
    spot: usize,
    best: i64,
    since: u64,
    mood: &'static str,
}

#[derive(Default)]
pub struct War {
    hosts: [Host; HOSTS],
    /// Home first, then every Town Center far from it.
    pub(super) bases: Vec<TileCoord>,
    retreat_until: u64,
    /// Realms that beat a host: until when another victim is preferred.
    feared: BTreeMap<u64, u64>,
    /// Realms that beat a host: how strong we must be before we come again, and until when that
    /// holds. Forgetting it feeds them one small army after the other.
    beaten: BTreeMap<u64, (f64, u64)>,
    sent: BTreeMap<EntityId, (TileCoord, u64)>,
    swept: BTreeMap<TileCoord, u64>,
    /// The rider who looks for enemies; never part of the army.
    pub(super) spy: Option<EntityId>,
    scout_goal: Option<(TileCoord, u64)>,
    /// Soldiers who look for enemies one by one, with goal and patience.
    seekers: BTreeMap<EntityId, (TileCoord, u64)>,
    /// The farthest place where an enemy unit was met while no building is known.
    trail: Option<(TileCoord, u64)>,
    /// The last raid on each base: how strong, where, when. The view is not always there.
    alarms: BTreeMap<TileCoord, (f64, TileCoord, u64)>,
    profiles: BTreeMap<u16, Profile>,
    looking: usize,
    /// Where the walk to unseen country ended, and that country: places for bridges.
    shores: Vec<(TileCoord, TileCoord)>,
}

impl War {
    /// Where the biggest host of at least `size` men stands.
    pub(super) fn spearhead(&self, size: usize) -> Option<TileCoord> {
        self.hosts
            .iter()
            .filter(|h| h.front.len() >= size && h.victim.is_some())
            .max_by_key(|h| h.front.len())
            .and_then(|h| h.place)
    }

    pub(super) fn idle(&self) -> bool {
        self.hosts.iter().all(|h| h.front.is_empty())
    }

    pub(super) fn fears(&self, owner: u64) -> bool {
        self.feared.contains_key(&owner)
    }

    pub(super) fn forget(&mut self, id: EntityId) {
        self.sent.remove(&id);
    }
}

/// What a base has to hand out: which one it is, who stands there and how many stay.
struct Post<'a> {
    i: usize,
    base: TileCoord,
    present: &'a [Unit],
    guard: f64,
    stay: usize,
}

/// What a guard knows about the raid it faces.
struct Watch {
    base: TileCoord,
    alarm: Option<TileCoord>,
    guard: f64,
    danger: f64,
}

/// Who stands in front: neither bow nor ram nor spear.
fn blade(p: &Profile) -> bool {
    !p.ranged && !p.siege && !p.naval && p.line != UnitKind::Spearman
}

pub(super) fn harmless(kind: B) -> bool {
    kind.is_wall() || kind.is_gate() || matches!(kind, B::Farm | B::Road | B::Bridge | B::FishTrap)
}

pub(super) fn fort(kind: B) -> bool {
    arrows(kind) > 0
}

/// What keeps a realm in the game.
pub(super) fn trains(kind: B) -> bool {
    matches!(
        kind,
        B::TownCenter
            | B::Barracks
            | B::ArcheryRange
            | B::Stable
            | B::SiegeWorkshop
            | B::Castle
            | B::Dock
            | B::Monastery
            | B::Market
            | B::Wonder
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

pub(super) fn mean(units: &[Unit]) -> TileCoord {
    let n = units.len().max(1) as i64;
    let (x, y) = units.iter().fold((0_i64, 0_i64), |(x, y), u| {
        (x + i64::from(u.tile().x), y + i64::from(u.tile().y))
    });
    TileCoord::new((x / n) as i32, (y / n) as i32)
}

fn nearest(bases: &[TileCoord], tile: TileCoord) -> usize {
    (0..bases.len())
        .min_by_key(|i| (distance_squared(bases[*i], tile), *i))
        .unwrap_or(0)
}
