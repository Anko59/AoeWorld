//! Work on the land: fields, camps, crews, sites, hunting, and the ways out of a bad start.
mod crews;
mod escape;
mod fields;
mod food;
mod hands;
mod mines;
mod sites;
mod wood;

use super::Turn;
use aoe_sdk::{EntityId, TileCoord};
use std::collections::BTreeSet;

type Busy = BTreeSet<EntityId>;

/// Whether somebody from home can stand somewhere beside this place. Asking for one tile only
/// strikes out whole forests and mines on broken ground.
pub(super) fn approach(turn: &Turn<'_>, home: TileCoord, at: TileCoord) -> bool {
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
