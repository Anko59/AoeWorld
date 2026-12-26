//! Which way round the land a ship sails. A search over the regions finds the
//! chunks the course crosses, and only the points where it turns are kept: the
//! exact tile search then goes from turn to turn. Without them it steered for
//! the tile nearest the goal, so a ship sailed to the end of the first bay in
//! its way and flooded the whole bay to find the way out.
use super::flood::Node;
use super::{ANY_PLAYER, CHUNK, RegionGround, Regions, label, lazy};
use crate::navigation::heuristic;
use aoe_core::TileCoord;
use std::collections::{BTreeMap, BTreeSet};

mod rounds;
pub use rounds::{RegionVisit, Rounds};

/// The cheapest way found into a region: its cost, the tile it enters by and
/// the region it comes from.
#[derive(Clone, Copy)]
struct Entry {
    cost: u64,
    tile: TileCoord,
    parent: Node,
}

impl Regions {
    /// The tiles between `from` and `to` where a course turns, in order; none
    /// when the straight line is clear. `None` when the regions do not join
    /// the ends. For ground without gates or one-way steps, as water is.
    pub fn course(
        &mut self,
        ground: &dyn RegionGround,
        from: TileCoord,
        to: TileCoord,
    ) -> Option<Vec<TileCoord>> {
        if self.clear_ray(ground, ANY_PLAYER, from, to) {
            return Some(Vec::new());
        }
        let start = self.lazy_node(ground, from)?;
        let goal = self.lazy_node(ground, to)?;
        let entries = self.course_entries(ground, (start, from), (goal, to));
        let mut points = vec![to];
        let mut node = goal;
        while node != start {
            let entry = entries.get(&node)?;
            points.push(entry.tile);
            node = entry.parent;
        }
        points.reverse();
        // Keep a point only where the next one is out of sight.
        let mut turns = Vec::new();
        let mut last = from;
        for pair in points.windows(2) {
            if !self.clear_ray(ground, ANY_PLAYER, last, pair[1]) {
                last = pair[0];
                turns.push(last);
            }
        }
        Some(turns)
    }

    /// A* over the regions, from entry tile to entry tile in straight lines.
    fn course_entries(
        &mut self,
        ground: &dyn RegionGround,
        (start, from): (Node, TileCoord),
        (goal, to): (Node, TileCoord),
    ) -> BTreeMap<Node, Entry> {
        let first = Entry {
            cost: 0,
            tile: from,
            parent: start,
        };
        let mut entries = BTreeMap::from([(start, first)]);
        let mut open = BTreeSet::from([(heuristic(from, to), start)]);
        while let Some((_, node)) = open.pop_first() {
            if node == goal || !ground.available() {
                break;
            }
            let at = entries[&node];
            for (next, tile) in self.crossings(ground, node, at.tile, to) {
                let cost = at.cost + heuristic(at.tile, tile);
                let known = entries.get(&next).copied();
                if known.is_some_and(|known| known.cost <= cost) {
                    continue;
                }
                if let Some(known) = known {
                    open.remove(&(known.cost + heuristic(known.tile, to), next));
                }
                let parent = node;
                entries.insert(next, Entry { cost, tile, parent });
                open.insert((cost + heuristic(tile, to), next));
            }
        }
        entries
    }

    /// The regions beside `node`, each with the tile to enter it by: the one
    /// that adds least to the way from `at` to `to`.
    fn crossings(
        &mut self,
        ground: &dyn RegionGround,
        node: Node,
        at: TileCoord,
        to: TileCoord,
    ) -> BTreeMap<Node, TileCoord> {
        let (chunk, own) = node;
        self.load(ground, chunk);
        let origin = label::origin(self.key(chunk));
        let current = &self.pending[&chunk];
        let mut steps = Vec::new();
        for cell in lazy::border_cells() {
            if current.labels.at(cell) != own {
                continue;
            }
            let (x, y) = (cell as i32 % CHUNK, cell as i32 / CHUNK);
            for (direction, (dx, dy)) in label::NEIGHBOURS.into_iter().enumerate() {
                if (0..CHUNK).contains(&(x + dx)) && (0..CHUNK).contains(&(y + dy)) {
                    continue;
                }
                if !current.steps.at(cell).allows(direction, self.bucket) {
                    continue;
                }
                let next = TileCoord::new(origin.x + x + dx, origin.y + y + dy);
                if let Some(other) = self.chunk_of(next) {
                    steps.push((other, next));
                }
            }
        }
        let mut best = BTreeMap::<Node, (u64, i32, i32)>::new();
        for (other, next) in steps {
            self.load(ground, other);
            let label = self.pending[&other].labels.at(label::index(next));
            if label == 0 {
                continue;
            }
            let key = (heuristic(at, next) + heuristic(next, to), next.y, next.x);
            best.entry((other, label))
                .and_modify(|kept| *kept = key.min(*kept))
                .or_insert(key);
        }
        best.into_iter()
            .map(|(node, (_, y, x))| (node, TileCoord::new(x, y)))
            .collect()
    }
}

#[path = "course/tests.rs"]
#[cfg(test)]
mod tests;
