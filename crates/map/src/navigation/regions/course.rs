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
        self.checked_course(ground, from, to, 64)
    }

    fn checked_course(
        &mut self,
        ground: &dyn RegionGround,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) -> Option<Vec<TileCoord>> {
        // A dock can seal the goal in a small pocket. Probe both ends
        // before A* visits the whole sea. Exhaustion proves nothing.
        use super::RegionReachability;
        match self.reachable_bounded(ground, ANY_PLAYER, from, to, limit) {
            RegionReachability::Unreachable => None,
            RegionReachability::Straight => Some(Vec::new()),
            _ => self.search_course(ground, from, to),
        }
    }

    fn search_course(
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
        let kept = |cache: &ChunkCache| cache.crossings.iter().any(|(of, _)| *of == own);
        if !self.adjacency.get(&chunk).is_some_and(kept) {
            // Labelling a neighbour drops the cache, so keep it afterwards.
            let runs = self.landings(ground, node);
            let cache = self.adjacency.entry(chunk).or_default();
            cache.crossings.push((own, runs));
        }
        let runs = self.adjacency[&chunk]
            .crossings
            .iter()
            .find(|(of, _)| *of == own);
        let mut best = BTreeMap::<Node, (u64, i32, i32)>::new();
        for run in runs.map(|(_, runs)| runs.as_slice()).unwrap_or_default() {
            let key = run.tiles().map(|next| {
                let cost = heuristic(at, next) + heuristic(next, to);
                (cost, next.y, next.x)
            });
            if let Some(key) = key.min() {
                best.entry(run.node)
                    .and_modify(|kept| *kept = key.min(*kept))
                    .or_insert(key);
            }
        }
        best.into_iter()
            .map(|(node, (_, y, x))| (node, TileCoord::new(x, y)))
            .collect()
    }

    /// Every tile a step out of the chunk from `node` lands on, in runs. Kept
    /// because a scout asks for them again at every region it reads.
    fn landings(&mut self, ground: &dyn RegionGround, (chunk, own): Node) -> Vec<Run> {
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
        let mut landed = Vec::with_capacity(steps.len());
        for (other, next) in steps {
            self.load(ground, other);
            let label = self.pending[&other].labels.at(label::index(next));
            if label != 0 {
                landed.push(((other, label), next.y, next.x));
            }
        }
        landed.sort_unstable();
        landed.dedup();
        runs(landed)
    }
}

/// A node's label, the direction asked (reverse or not) and its neighbours.
type CachedAdjacency = (u16, bool, Vec<(u32, u16)>);

/// What was last worked out about the neighbours of one chunk's nodes.
#[derive(Debug, Default)]
pub(super) struct ChunkCache {
    /// Before the per-player gate filter, as `lazy::adjacent` found them.
    pub(super) adjacent: Vec<CachedAdjacency>,
    /// By own label: the tiles a step out of the chunk lands on.
    crossings: Vec<(u16, Vec<Run>)>,
}

/// Neighbouring landing tiles of one region, east or south of the first.
#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    node: Node,
    first: TileCoord,
    len: u8,
    south: bool,
}

impl Run {
    fn tiles(self) -> impl Iterator<Item = TileCoord> {
        let (dx, dy) = if self.south { (0, 1) } else { (1, 0) };
        (0..i32::from(self.len))
            .map(move |i| TileCoord::new(self.first.x + i * dx, self.first.y + i * dy))
    }

    /// Takes in `next` when it continues the run.
    fn grow(&mut self, node: Node, next: TileCoord, south: bool) -> bool {
        let (dx, dy) = if south { (0, 1) } else { (1, 0) };
        let len = i32::from(self.len);
        let end = TileCoord::new(self.first.x + len * dx, self.first.y + len * dy);
        let fits = self.node == node && (len == 1 || self.south == south) && next == end;
        if fits && self.len < u8::MAX {
            (self.len, self.south) = (self.len + 1, south);
            return true;
        }
        false
    }
}

/// Rows first, then what stands alone as columns: a border has both.
fn runs(sorted: Vec<(Node, i32, i32)>) -> Vec<Run> {
    fn push(out: &mut Vec<Run>, node: Node, first: TileCoord, south: bool) {
        if !out
            .last_mut()
            .is_some_and(|run| run.grow(node, first, south))
        {
            let (len, south) = (1, false);
            out.push(Run {
                node,
                first,
                len,
                south,
            });
        }
    }
    let mut rows = Vec::new();
    for (node, y, x) in sorted {
        push(&mut rows, node, TileCoord::new(x, y), false);
    }
    let (mut out, mut alone): (Vec<Run>, Vec<Run>) = rows.into_iter().partition(|run| run.len > 1);
    alone.sort_unstable_by_key(|run| (run.node, run.first.x, run.first.y));
    let mut columns = Vec::new();
    for run in alone {
        push(&mut columns, run.node, run.first, true);
    }
    out.append(&mut columns);
    out
}

#[path = "course/tests.rs"]
#[cfg(test)]
mod tests;
