//! Queries over demand-built labels for an observer with sparse map knowledge.
use super::{Cells, RegionGround, RegionTile, Regions, label, lazy::Node};
use aoe_core::TileCoord;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

pub(super) type ReachableChunks = BTreeMap<u32, BTreeSet<u16>>;

mod route;
mod spread;
pub use spread::{March, Spread};

pub(super) fn octile(a: TileCoord, b: TileCoord) -> u32 {
    let (dx, dy) = (a.x.abs_diff(b.x), a.y.abs_diff(b.y));
    10 * dx.max(dy) + 4 * dx.min(dy)
}

impl Regions {
    /// The public terrain steps from a cell, including across chunk seams,
    /// in `RegionChunk::STEP_OFFSETS` order. This excludes gate permissions.
    pub fn sparse_steps(&mut self, ground: &dyn RegionGround, tile: TileCoord) -> u8 {
        let Some(chunk) = self.chunk_of(tile) else {
            return 0;
        };
        self.load(ground, chunk);
        let steps = self.pending[&chunk].steps.at(label::index(tile));
        label::NEIGHBOURS
            .into_iter()
            .enumerate()
            .filter(|&(direction, _)| steps.allows(direction, self.bucket))
            .fold(0, |mask, (direction, _)| mask | (1 << direction))
    }

    /// The reachable tile closest to an exploration target by octile distance
    /// (ties go to lower y, then lower x). Only regions connected to the
    /// origin are considered, even if the target is deep in unknown terrain.
    pub fn sparse_frontier(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        target: TileCoord,
    ) -> Option<TileCoord> {
        if !ground.available() {
            return None;
        }
        self.chunk_of(target)?;
        if ground.tile(target) != RegionTile::Blocked
            && self.reachable(ground, player, from, target)
        {
            return Some(target);
        }
        let start = self.lazy_node(ground, from)?;
        if !self.allowed_node(player, start, start) {
            return None;
        }
        if let Some(frontier) = self.proofs.sparse_frontier(player, start, target) {
            return Some(frontier);
        }
        let reachable = match self.proofs.sparse_reach(player, start) {
            Some(cached) => cached,
            None => {
                let reached = Arc::new(self.sparse_closure(ground, player, start));
                if !ground.available() {
                    return None;
                }
                self.proofs
                    .keep_sparse_reach(player, start, reached.clone());
                reached
            }
        };
        let mut order: Vec<_> = reachable
            .iter()
            .map(|(&chunk, labels)| {
                let at = label::origin(self.key(chunk));
                let near = TileCoord::new(
                    target.x.clamp(at.x, at.x + super::CHUNK - 1),
                    target.y.clamp(at.y, at.y + super::CHUNK - 1),
                );
                (octile(near, target), chunk, labels, at, near)
            })
            .collect();
        order.sort_unstable_by_key(|&(lower_bound, chunk, ..)| (lower_bound, chunk));
        let mut best = (octile(from, target), from.y, from.x);
        for (lower_bound, chunk, wanted, at, near) in order {
            if lower_bound > best.0 {
                break;
            }
            let labels = &self.pending[&chunk].labels;
            if matches!(labels, Cells::Uniform(label) if wanted.contains(label)) {
                best = best.min((lower_bound, near.y, near.x));
                continue;
            }
            self.stats.frontier_cells += super::CELLS as u64;
            for cell in 0..super::CELLS {
                if wanted.contains(&labels.at(cell)) {
                    let tile = TileCoord::new(
                        at.x + cell as i32 % super::CHUNK,
                        at.y + cell as i32 / super::CHUNK,
                    );
                    best = best.min((octile(tile, target), tile.y, tile.x));
                }
            }
        }
        let frontier = TileCoord::new(best.2, best.1);
        self.proofs
            .keep_sparse_frontier(player, start, target, frontier);
        Some(frontier)
    }

    fn sparse_closure(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        start: Node,
    ) -> ReachableChunks {
        let mut queue = VecDeque::from([start]);
        let mut chunks = ReachableChunks::from([(start.0, BTreeSet::from([start.1]))]);
        while let Some(node) = queue.pop_front().filter(|_| ground.available()) {
            self.stats.searched += 1;
            for (chunk, label) in self.adjacent(ground, player, node, start, false) {
                if chunks.entry(chunk).or_default().insert(label) {
                    queue.push_back((chunk, label));
                }
            }
        }
        chunks
    }
}
