//! Reconstruct a walk by locating a crossing between each pair of labels.
use super::{Node, RegionGround, Regions, TileCoord, label, octile};
use crate::navigation::heuristic;
use crate::navigation::regions::{CELLS, CHUNK, lazy::border_cells};
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

fn tile_at(origin: TileCoord, cell: usize) -> TileCoord {
    TileCoord::new(
        origin.x + cell as i32 % CHUNK,
        origin.y + cell as i32 / CHUNK,
    )
}

impl Regions {
    /// Recover a walk from the sparse region graph. Used when a detailed
    /// search for a convenient route has exhausted its work allowance.
    pub fn sparse_route(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
    ) -> Option<Vec<TileCoord>> {
        let start = self.lazy_node(ground, from)?;
        let goal = self.lazy_node(ground, to)?;
        if !self.allowed_node(player, start, start) || !self.allowed_node(player, goal, start) {
            return None;
        }
        let mut open = BTreeSet::from([(0, start)]);
        let mut parents = BTreeMap::from([(start, start)]);
        while let Some((_, node)) = open.pop_first().filter(|_| ground.available()) {
            if node == goal {
                let mut labels = vec![goal];
                while let Some(&node) = labels.last().filter(|&&node| node != start) {
                    labels.push(parents[&node]);
                }
                labels.reverse();
                return self.stitch(&labels, from, to);
            }
            for next in self.adjacent(ground, player, node, start, false) {
                if let Entry::Vacant(slot) = parents.entry(next) {
                    slot.insert(node);
                    let near = label::origin(self.key(next.0));
                    open.insert((octile(near, to), next));
                }
            }
        }
        None
    }

    fn stitch(&self, labels: &[Node], mut at: TileCoord, to: TileCoord) -> Option<Vec<TileCoord>> {
        let mut path = vec![at];
        for pair in labels.windows(2) {
            let (exit, entry) = self.crossing(pair[0], pair[1], at, to, false)?;
            self.walk_label(pair[0], at, exit, &mut path)?;
            path.push(entry);
            at = entry;
        }
        self.walk_label(*labels.last()?, at, to, &mut path)?;
        Some(path)
    }

    fn crossing(
        &self,
        (chunk, region): Node,
        (other, wanted): Node,
        from: TileCoord,
        goal: TileCoord,
        price_step: bool,
    ) -> Option<(TileCoord, TileCoord)> {
        let source = &self.pending[&chunk];
        let target = &self.pending[&other];
        let origin = label::origin(self.key(chunk));
        let candidates: Vec<_> = if chunk == other {
            (0..CELLS).collect()
        } else {
            border_cells().collect()
        };
        let mut best = None;
        for cell in candidates {
            if source.labels.at(cell) != region {
                continue;
            }
            let tile = tile_at(origin, cell);
            for (direction, (dx, dy)) in label::NEIGHBOURS.into_iter().enumerate() {
                let next = TileCoord::new(tile.x + dx, tile.y + dy);
                if source.steps.at(cell).allows(direction, self.bucket)
                    && self.chunk_of(next) == Some(other)
                    && target.labels.at(label::index(next)) == wanted
                {
                    let cost = if price_step {
                        heuristic(from, tile) + heuristic(tile, next) + heuristic(next, goal)
                    } else {
                        u64::from(octile(from, tile) + octile(next, goal))
                    };
                    let key = (cost, tile, next);
                    best = Some(best.map_or(key, |previous| key.min(previous)));
                }
            }
        }
        best.map(|(_, exit, entry)| (exit, entry))
    }

    fn walk_label(
        &self,
        (chunk, region): Node,
        from: TileCoord,
        to: TileCoord,
        path: &mut Vec<TileCoord>,
    ) -> Option<()> {
        if from == to {
            return Some(());
        }
        let origin = label::origin(self.key(chunk));
        let raster = &self.pending[&chunk];
        let (start, goal) = (label::index(from), label::index(to));
        let mut parents = [None; CELLS];
        parents[start] = Some(start as u16);
        let mut queue = VecDeque::from([start]);
        while let Some(cell) = queue.pop_front() {
            if cell == goal {
                let offset = path.len();
                let mut at = cell;
                while at != start {
                    path.push(tile_at(origin, at));
                    at = usize::from(parents[at]?);
                }
                path[offset..].reverse();
                return Some(());
            }
            for direction in 0..8 {
                let Some(next) = label::neighbour(cell, direction) else {
                    continue;
                };
                if parents[next].is_none()
                    && raster.labels.at(next) == region
                    && raster.steps.at(cell).allows(direction, self.bucket)
                {
                    parents[next] = Some(cell as u16);
                    queue.push_back(next);
                }
            }
        }
        None
    }
}

impl Regions {
    /// Estimate a march with A* over the same directed regions and crossings
    /// as a sparse route. Keep one entry per region, so the crossing chosen
    /// for a winding coast can differ from a full tile search. Price the
    /// actual walk within each region, including the last one.
    pub fn march_cost(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
    ) -> Option<u64> {
        if self.clear_ray(ground, player, from, to) {
            return Some(heuristic(from, to));
        }
        let start = self.lazy_node(ground, from)?;
        let goal = self.lazy_node(ground, to)?;
        if !self.allowed_node(player, start, start) || !self.allowed_node(player, goal, start) {
            return None;
        }
        let mut open = BTreeSet::from([(heuristic(from, to), start)]);
        let mut entries = BTreeMap::from([(start, (0, from))]);
        while let Some((_, node)) = open.pop_first().filter(|_| ground.available()) {
            let (spent, at) = entries[&node];
            let leg = |regions: &Self, exit| {
                if regions.clear_ray(ground, player, at, exit) {
                    Some(heuristic(at, exit))
                } else {
                    regions.label_cost(node, at, exit)
                }
            };
            if node == goal {
                return Some(spent + leg(self, to)?);
            }
            for next in self.adjacent(ground, player, node, start, false) {
                let known = entries.get(&next).copied();
                if known.is_some_and(|(best, _)| best <= spent) {
                    continue;
                }
                let Some((exit, entry)) = self.crossing(node, next, at, to, true) else {
                    continue;
                };
                let step = heuristic(exit, entry);
                if known.is_some_and(|(best, _)| best <= spent + heuristic(at, exit) + step) {
                    continue;
                }
                let Some(cost) = leg(self, exit) else {
                    continue;
                };
                let cost = spent + cost + step;
                if let Some((best, previous)) = known {
                    if best <= cost {
                        continue;
                    }
                    open.remove(&(best + heuristic(previous, to), next));
                }
                entries.insert(next, (cost, entry));
                open.insert((cost + heuristic(entry, to), next));
            }
        }
        None
    }

    /// Only a blocked segment within one 32 by 32 chunk needs tile A*.
    fn label_cost(&self, (chunk, region): Node, from: TileCoord, to: TileCoord) -> Option<u64> {
        let origin = label::origin(self.key(chunk));
        let raster = &self.pending[&chunk];
        let (start, goal) = (label::index(from), label::index(to));
        let mut costs = [u64::MAX; CELLS];
        costs[start] = 0;
        let mut open = BTreeSet::from([(heuristic(from, to), start)]);
        while let Some((_, cell)) = open.pop_first() {
            if cell == goal {
                return Some(costs[cell]);
            }
            let at = tile_at(origin, cell);
            for direction in 0..8 {
                let Some(next) = label::neighbour(cell, direction) else {
                    continue;
                };
                if raster.labels.at(next) != region
                    || !raster.steps.at(cell).allows(direction, self.bucket)
                {
                    continue;
                }
                let tile = tile_at(origin, next);
                let cost = costs[cell] + heuristic(at, tile);
                if costs[next] <= cost {
                    continue;
                }
                let rest = heuristic(tile, to);
                if costs[next] != u64::MAX {
                    open.remove(&(costs[next] + rest, next));
                }
                costs[next] = cost;
                open.insert((cost + rest, next));
            }
        }
        None
    }
}
