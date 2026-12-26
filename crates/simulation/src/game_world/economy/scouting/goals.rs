//! Where the scouts of each player ride to, by squares of the ground: one table
//! for all that choose a goal in the same tick.
use super::near;
use crate::GameWorld;
use aoe_core::{EntityId, PlayerId, TileCoord};
use std::collections::BTreeMap;

/// Scouts keep this far apart while there is other dark ground.
pub(super) const APART_TILES: i32 = 48;

#[derive(Debug, Default)]
pub(super) struct Goals(BTreeMap<(PlayerId, i32, i32), Vec<(EntityId, TileCoord)>>);

fn square(player: PlayerId, tile: TileCoord) -> (PlayerId, i32, i32) {
    let side = |at: i32| at.div_euclid(APART_TILES);
    (player, side(tile.x), side(tile.y))
}

impl Goals {
    pub(super) fn of(world: &GameWorld) -> Self {
        let mut goals = Self::default();
        for (&id, job) in &world.economy.scouts {
            if let (Some(goal), Some(unit)) = (job.goal, world.unit(id)) {
                goals.add(unit.player, id, goal);
            }
        }
        goals
    }

    pub(super) fn add(&mut self, player: PlayerId, id: EntityId, goal: TileCoord) {
        self.0
            .entry(square(player, goal))
            .or_default()
            .push((id, goal));
    }

    pub(super) fn remove(&mut self, player: PlayerId, id: EntityId, goal: TileCoord) {
        if let Some(goals) = self.0.get_mut(&square(player, goal)) {
            goals.retain(|&(other, _)| other != id);
        }
    }

    /// How far `tile` is from the goal of the player's nearest other scout,
    /// when that is less than `APART_TILES`.
    pub(super) fn close(&self, player: PlayerId, id: EntityId, tile: TileCoord) -> Option<i32> {
        let (_, x, y) = square(player, tile);
        (y - 1..=y + 1)
            .flat_map(|y| (x - 1..=x + 1).map(move |x| (player, x, y)))
            .filter_map(|square| self.0.get(&square))
            .flatten()
            .filter(|&&(other, _)| other != id)
            .map(|&(_, goal)| near(goal, tile))
            .filter(|&away| away < APART_TILES)
            .min()
    }
}
