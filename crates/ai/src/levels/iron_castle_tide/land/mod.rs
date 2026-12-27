//! Work on the land: fields, camps, crews, sites, hunting, and the ways out of a bad start.
mod build;
mod crews;
mod escape;
mod fields;
mod hunt;
mod mines;

use super::Turn;
use aoe_sdk::{
    BuildingKind as B, EntityId, ResourceKind as R, TileCoord, Unit, UnitTask, distance_squared,
};
use std::collections::BTreeSet;

type Busy = BTreeSet<EntityId>;

/// Whether somebody from home can stand somewhere beside this place. Asking for one tile only
/// strikes out whole forests and mines on broken ground.
pub(in crate::levels::iron_castle_tide) fn approach(
    turn: &Turn<'_>,
    home: TileCoord,
    at: TileCoord,
) -> bool {
    const SIDES: [(i32, i32); 8] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
    ];
    !turn.world.land_known(home)
        || (1..=3).any(|d| {
            SIDES.iter().any(|(x, y)| {
                turn.world
                    .land_reachable(home, TileCoord::new(at.x + x * d, at.y + y * d))
            })
        })
}

/// One tile on each side of a building: somebody must be able to stand there.
fn beside(kind: B, site: TileCoord) -> [TileCoord; 4] {
    [
        TileCoord::new(site.x - 1, site.y),
        TileCoord::new(site.x + kind.side(), site.y),
        TileCoord::new(site.x, site.y - 1),
        TileCoord::new(site.x, site.y + kind.depth()),
    ]
}

/// The best Villager to call away: idle or on wood, near, not already building.
fn free_hand<'a>(villagers: &'a [Unit], at: TileCoord, busy: &Busy) -> Option<&'a Unit> {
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
                900
            } else if v.state.gathering == Some(R::Gold) {
                80
            } else {
                110
            };
            (distance_squared(v.tile(), at) + extra, v.id())
        })
}
