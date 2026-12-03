//! A hostile building on an offensive line is broken only when it really
//! blocks the way. A house in a town of one-tile alleys is walked round in a
//! few steps; razing it first left armies hacking at houses while the
//! defenders stood unfought in the next alley (cramped engagement, roadmap
//! 12-03 item 15). A wall or gate is always broken, and so is a building
//! closing a passage, which has no short way round (the 11-19 rule, item 12).
use super::*;
use crate::game_world::movement_step::{CellHasher, tile_key};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::hash::BuildHasherDefault;

/// Path a march may spend walking round a building, beyond the building's
/// own width plus one (walls and gates are never walked round): round a
/// 2x2 house is about four tiles of path and
/// round a 4x4 Town Centre about eight, while round a wall line, or in at a
/// fort's far entrance (13 tiles in `breach.rs`'s test), is more.
const DETOUR_SLACK_TILES: u64 = 6;
const STEPS: [(i32, i32); 8] = [
    (0, -1),
    (-1, 0),
    (1, 0),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

impl GameWorld {
    /// True when `kind` can walk from `approach` (the near side of
    /// `blocker` on the line to `goal`) round the building to a tile nearer
    /// `goal` than every tile of its footprint, within the building's width
    /// plus `DETOUR_SLACK_TILES` of path. Static ground only: bodies move.
    pub(in crate::game_world) fn short_way_round(
        &self,
        player: PlayerId,
        kind: UnitKind,
        approach: TileCoord,
        blocker: EntityId,
        goal: WorldPosition,
    ) -> bool {
        // A wall or gate on the line is always broken: it is what an
        // offensive order is for, even when its line could be skirted (the
        // army-orders showpiece breaks one lone palisade). Only other
        // buildings, a town's houses, are walked round.
        let Some(footprint) = self
            .economy
            .buildings
            .get(&blocker)
            .filter(|b| !b.kind.is_barrier())
            .map(|b| b.footprint)
        else {
            return false;
        };
        let squared = |tile: TileCoord| {
            WorldPosition::from_tile_center(tile).map_or(i64::MAX, |at| {
                (i64::from(at.x) - i64::from(goal.x)).pow(2)
                    + (i64::from(at.y) - i64::from(goal.y)).pow(2)
            })
        };
        let mut beyond = i64::MAX;
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                beyond = beyond.min(squared(TileCoord::new(x, y)));
            }
        }
        let width = footprint.width().max(footprint.height()).max(1) as u64 + 1;
        // The search is bounded by geometry, not a counter: no path longer than
        // the detour is ever extended, so it visits at most a square of
        // twice that side round `approach`.
        let longest_detour = (width + DETOUR_SLACK_TILES) * 1024;
        let mut reached: HashMap<u64, u64, BuildHasherDefault<CellHasher>> =
            HashMap::with_capacity_and_hasher(64, BuildHasherDefault::default());
        reached.insert(tile_key(approach), 0);
        let mut frontier = BinaryHeap::from([Reverse((0_u64, approach.y, approach.x))]);
        while let Some(Reverse((cost, y, x))) = frontier.pop() {
            let tile = TileCoord::new(x, y);
            if reached.get(&tile_key(tile)) != Some(&cost) {
                continue;
            }
            if squared(tile) < beyond {
                return true;
            }
            for (dx, dy) in STEPS {
                let next = TileCoord::new(x + dx, y + dy);
                let next_cost = cost + if dx == 0 || dy == 0 { 1024 } else { 1448 };
                if next_cost > longest_detour
                    || reached
                        .get(&tile_key(next))
                        .is_some_and(|&old| old <= next_cost)
                    || self.economy.blocked_tiles.contains(&next)
                    || (dx != 0
                        && dy != 0
                        && [TileCoord::new(x + dx, y), TileCoord::new(x, y + dy)]
                            .iter()
                            .any(|t| self.economy.blocked_tiles.contains(t)))
                    || !self.route_tile_admitted(player, next)
                    || !self.unit_step_clear(kind, tile, next).unwrap_or(false)
                {
                    continue;
                }
                reached.insert(tile_key(next), next_cost);
                frontier.push(Reverse((next_cost, next.y, next.x)));
            }
        }
        false
    }
}
