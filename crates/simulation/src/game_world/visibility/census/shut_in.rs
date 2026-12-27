//! Villagers nobody can use: they stand idle on ground that buildings, trees,
//! water and cliffs close all round. A computer player looks for its own by
//! the same rule on the land it knows (`aoe_sdk`, `world/land/pockets.rs`);
//! this reads the real ground of every player.
use crate::{GameWorld, Terrain};
use aoe_core::{PlayerId, TileCoord};
use aoe_map::RouteTerrain;
use std::collections::{BTreeMap, BinaryHeap};

#[cfg(test)]
mod tests;

/// Ground that leads this many tiles away from somebody is open to them.
const OPEN_REACH: i32 = 256;
/// So many joined tiles are open ground too: an island, or a small map.
const OPEN_TILES: usize = 8_192;
/// A diagonal step needs a free corner, so the four sides decide. Only a
/// bridge joins two tiles by their corners alone.
const STEPS: [(i32, i32); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
    (1, -1),
];

/// The grounds seen so far: the one of each tile, and whether it is open.
#[derive(Default)]
struct Grounds {
    of: BTreeMap<TileCoord, usize>,
    open: Vec<bool>,
}

impl GameWorld {
    /// How many of `player`'s villagers, one on each of the tiles `idle`,
    /// stand on closed ground.
    pub(super) fn shut_in(&self, player: PlayerId, idle: &[TileCoord]) -> u64 {
        let mut grounds = Grounds::default();
        idle.iter()
            .filter(|&&at| !self.open_ground(player, at, &mut grounds))
            .count() as u64
    }

    fn open_ground(&self, player: PlayerId, start: TileCoord, grounds: &mut Grounds) -> bool {
        if let Some(&known) = grounds.of.get(&start) {
            return grounds.open[known];
        }
        let own = grounds.open.len();
        grounds.open.push(true);
        grounds.of.insert(start, own);
        let mut tiles = 1;
        // The farthest tile first: open ground leads away in a few steps, and
        // only a closed one is walked whole.
        let mut edge = BinaryHeap::from([(0, start.y, start.x)]);
        while let Some((away, y, x)) = edge.pop() {
            if away >= OPEN_REACH || tiles >= OPEN_TILES {
                return true;
            }
            let from = TileCoord::new(x, y);
            for (dx, dy) in STEPS {
                let to = TileCoord::new(x + dx, y + dy);
                if grounds.of.get(&to) == Some(&own) || !self.leads_on(player, from, to) {
                    continue;
                }
                // Only an open ground is left before all of it is seen.
                if grounds.of.insert(to, own).is_some() {
                    return true;
                }
                tiles += 1;
                let away = (to.x - start.x).abs().max((to.y - start.y).abs());
                edge.push((away, to.y, to.x));
            }
        }
        grounds.open[own] = false;
        false
    }

    /// Whether a villager of `player` can go from a tile to the next one. A
    /// gate that opens for them shuts nobody in. Asks the ground itself and
    /// fills none of the caches the game plays with.
    fn leads_on(&self, player: PlayerId, from: TileCoord, to: TileCoord) -> bool {
        let corner = from.x != to.x && from.y != to.y;
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return !corner
                && self.terrain.passable(to, self.config)
                && self.route_tile_admitted(player, to);
        };
        let bridge = overlay.bridge_edge(from, to);
        if bridge == Some(false) || (corner && bridge.is_none()) {
            return false;
        }
        self.gate_tile_admitted(player, to)
            && generator
                .route_walkable(overlay, to, &|| false)
                .unwrap_or(false)
            && (bridge == Some(true)
                || generator
                    .route_edge_clear(from, to, &|| false)
                    .unwrap_or(false))
    }
}
