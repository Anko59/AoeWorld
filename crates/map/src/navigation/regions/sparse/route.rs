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

    pub(super) fn crossing(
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
