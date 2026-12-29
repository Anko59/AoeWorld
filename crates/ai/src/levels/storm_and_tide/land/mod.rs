//! What the ground gives: forests and gold seen from every town of ours, fields and who tends
//! them, beasts, roofs for hunted Villagers, and sites. Wood decides: the next Lumber Camp is
//! paid before anything else, and nothing here gives up for good.
mod build;
mod crews;
mod fields;
mod hunt;
mod wood;
mod yard;

use super::Turn;
use aoe_sdk::{
    Building, BuildingKind as B, Economy, EntityId, ResourceKind as R, Stockpile, TileCoord, Unit,
    UnitTask, distance_squared,
};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Land {
    grove: Option<TileCoord>,
    lode: Option<TileCoord>,
    /// Wood within 24 tiles of home.
    pub(super) timber: u32,
    /// Since when the town saves for an age, and until when it must not.
    saving_since: u64,
    saving_off: u64,
    /// Since when no House finds a place.
    pub(super) boxed: u64,
}

impl Land {
    /// An age is saved for only when its price is close at the present income: a Town Center that
    /// stands still for ten minutes costs twenty Villagers.
    pub(super) fn save_for(
        &mut self,
        price: Stockpile,
        eco: &Economy,
        reach: f64,
        now: u64,
        hz: u64,
    ) -> bool {
        let s = eco.stockpile();
        let r = eco.state.recent_deliveries;
        let wait = |need: u32, have: u32, income: f64| {
            f64::from(need.saturating_sub(have)) / income.max(1.0)
        };
        let far = wait(price.food, s.food, r[0] as f64).max(wait(price.gold, s.gold, r[2] as f64));
        if now < self.saving_off || far > reach {
            self.saving_since = 0;
            return false;
        }
        if self.saving_since == 0 {
            self.saving_since = now;
        }
        if now > self.saving_since + 170 * hz {
            self.saving_since = 0;
            self.saving_off = now + 60 * hz;
            return false;
        }
        true
    }
}

const BESIDE: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
];

/// Whether somebody from home can stand somewhere near this tile; one tile says little in a
/// forest.
fn approach(turn: &Turn<'_>, home: TileCoord, at: TileCoord) -> bool {
    let world = turn.world;
    !world.land_known(home)
        || (1..=3).any(|r| {
            BESIDE
                .iter()
                .any(|d| world.land_reachable(home, TileCoord::new(at.x + d.0 * r, at.y + d.1 * r)))
        })
}

fn towns_of(buildings: &[Building], home: TileCoord) -> Vec<TileCoord> {
    let mut towns: Vec<TileCoord> = buildings
        .iter()
        .filter(|b| b.kind() == B::TownCenter && b.complete())
        .map(Building::center)
        .collect();
    if towns.is_empty() {
        towns.push(home);
    }
    towns
}

/// The best Villager to call away: idle or on wood, near, not already building.
fn free_hand<'a>(
    villagers: &'a [Unit],
    at: TileCoord,
    busy: &BTreeSet<EntityId>,
) -> Option<&'a Unit> {
    villagers
        .iter()
        .filter(|v| {
            !busy.contains(&v.id())
                && !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding)
        })
        .min_by_key(|v| {
            let extra = if v.idle() {
                0
            } else if v.state.task == UnitTask::Farming {
                500
            } else if v.state.gathering == Some(R::Wood) {
                60
            } else {
                140
            };
            (distance_squared(v.tile(), at) + extra, v.id())
        })
}
