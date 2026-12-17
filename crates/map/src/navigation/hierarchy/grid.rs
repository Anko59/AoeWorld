//! One transient dense chunk, reused for all portal floods, then discarded.
//! The retained graph holds only costs and component labels, not tile edges.
use super::*;

pub(super) const CELLS: usize = (CHUNK_TILES * CHUNK_TILES) as usize;
const OFFSETS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

pub(super) fn index(tile: TileCoord) -> usize {
    (tile.y.rem_euclid(CHUNK_TILES) * CHUNK_TILES + tile.x.rem_euclid(CHUNK_TILES)) as usize
}

pub(super) fn tile(key: Key, index: usize) -> TileCoord {
    TileCoord::new(
        key.0 * CHUNK_TILES + index as i32 % CHUNK_TILES,
        key.1 * CHUNK_TILES + index as i32 / CHUNK_TILES,
    )
}

#[derive(Debug)]
pub(super) enum Labels {
    Empty,
    Open,
    Tiles(Box<[u16; CELLS]>),
}
impl Labels {
    pub(super) fn bytes(&self) -> usize {
        match self {
            Self::Tiles(_) => std::mem::size_of::<[u16; CELLS]>(),
            Self::Empty | Self::Open => 0,
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &u16> {
        (0..CELLS).map(move |at| match self {
            Self::Empty => &0,
            Self::Open => &1,
            Self::Tiles(labels) => &labels[at],
        })
    }
}
impl std::ops::Index<usize> for Labels {
    type Output = u16;
    fn index(&self, at: usize) -> &Self::Output {
        assert!(at < CELLS);
        match self {
            Self::Empty => &0,
            Self::Open => &1,
            Self::Tiles(labels) => &labels[at],
        }
    }
}

pub(super) struct Grid {
    // Direction bits index OFFSETS. Incoming bits point to predecessors.
    outgoing: Box<[u8; CELLS]>,
    incoming: Box<[u8; CELLS]>,
    mud: Box<[bool; CELLS]>,
    pub(super) open: Box<[bool; CELLS]>,
    flat: bool,
    pub(super) uniform_height: bool,
}

impl std::fmt::Debug for Grid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grid").finish_non_exhaustive()
    }
}

impl Grid {
    pub(super) fn new(ground: &Ground<'_>, key: Key) -> Result<Self> {
        let cells = ground.generator.navigation_cells(key, ground.cancelled)?;
        Self::from_cells(ground, key, &cells)
    }

    pub(super) fn from_cells(
        ground: &Ground<'_>,
        key: Key,
        cells: &[Option<WalkCell>],
    ) -> Result<Self> {
        let mut grid = Self {
            outgoing: Box::new([0; CELLS]),
            incoming: Box::new([0; CELLS]),
            mud: Box::new([false; CELLS]),
            open: Box::new([false; CELLS]),
            flat: false,
            uniform_height: false,
        };
        let height = cells
            .iter()
            .flatten()
            .next()
            .map(|cell| cell.game_height_level);
        grid.uniform_height = cells
            .iter()
            .flatten()
            .all(|cell| Some(cell.game_height_level) == height);
        // Every tile read below lies inside `key`; without a deck in this
        // chunk no bridge lookup can answer, so skip them all.
        let bridged = ground.overlay.bridge_in_chunk(key);
        for (at, cell) in cells.iter().enumerate() {
            let tile = tile(key, at);
            grid.mud[at] = cell.is_some_and(|cell| cell.mud);
            grid.open[at] = cell.is_some_and(|cell| {
                (cell.passable || (bridged && ground.overlay.bridge_connections(tile).is_some()))
                    && !ground.overlay.blocks_tile(tile)
                    && cell
                        .node
                        .is_none_or(|node| !ground.overlay.blocks_node(node))
            });
        }
        if bridged {
            grid.deck_steps(ground, key, cells)?;
        } else {
            grid.land_steps(ground, cells)?;
        }
        grid.index_edges();
        Ok(grid)
    }

    fn index_edges(&mut self) {
        // Shift each direction's bit plane to its destinations. Steps never
        // cross the rim of this grid, so no wraparound edges can be present.
        self.incoming.fill(0);
        for (dir, (dx, dy)) in OFFSETS.into_iter().enumerate() {
            let delta = dx + dy * CHUNK_TILES;
            let len = CELLS - delta.unsigned_abs() as usize;
            let from = (-delta).max(0) as usize;
            let to = delta.max(0) as usize;
            for (dest, &src) in self.incoming[to..to + len]
                .iter_mut()
                .zip(&self.outgoing[from..from + len])
            {
                *dest |= ((src >> dir) & 1) << (7 - dir);
            }
        }
        // Every possible directed step must be present for octile costs.
        let side = CHUNK_TILES as u32;
        let complete = 4 * (side - 1) * (side + side - 1);
        self.flat = self.open.iter().all(|open| *open)
            && !self.mud.contains(&true)
            && self
                .outgoing
                .iter()
                .map(|mask| mask.count_ones())
                .sum::<u32>()
                == complete;
    }

    fn land_steps(&mut self, ground: &Ground<'_>, cells: &[Option<crate::WalkCell>]) -> Result<()> {
        let mut surface = crate::navigation::surface::Surface::new();
        for (at, cell) in cells.iter().enumerate() {
            if let Some(cell) = cell
                && self.open[at]
                && cell.walkable_surface
            {
                surface.include(
                    at % CHUNK_TILES as usize + 1,
                    at / CHUNK_TILES as usize + 1,
                    cell.game_height_level,
                );
            }
        }
        if (ground.cancelled)() {
            return Err(EnvironmentPageError::Cancelled);
        }
        *self.outgoing = surface.masks();
        Ok(())
    }

    fn deck_steps(
        &mut self,
        ground: &Ground<'_>,
        key: Key,
        cells: &[Option<crate::WalkCell>],
    ) -> Result<()> {
        let edge = |a: usize, b: usize| {
            if let Some(clear) = ground.overlay.bridge_edge(tile(key, a), tile(key, b)) {
                return clear;
            }
            let (Some(a), Some(b)) = (cells[a], cells[b]) else {
                return false;
            };
            a.passable
                && b.passable
                && a.walkable_surface
                && b.walkable_surface
                && (i32::from(a.game_height_level) - i32::from(b.game_height_level)).abs() <= 1
        };
        for at in 0..CELLS {
            if (ground.cancelled)() {
                return Err(EnvironmentPageError::Cancelled);
            }
            if !self.open[at] {
                continue;
            }
            let from = tile(key, at);
            for (direction, (dx, dy)) in OFFSETS.iter().copied().enumerate() {
                let to = TileCoord::new(from.x + dx, from.y + dy);
                if !inside(key, to) {
                    continue;
                }
                let next = index(to);
                if !self.open[next] || !edge(at, next) {
                    continue;
                }
                if dx != 0 && dy != 0 && ground.overlay.bridge_edge(from, to) != Some(true) {
                    let horizontal = index(TileCoord::new(to.x, from.y));
                    let vertical = index(TileCoord::new(from.x, to.y));
                    if !self.open[horizontal]
                        || !self.open[vertical]
                        || !edge(at, horizontal)
                        || !edge(at, vertical)
                    {
                        continue;
                    }
                }
                self.outgoing[at] |= 1 << direction;
            }
        }
        Ok(())
    }

    fn neighbor(at: usize, direction: usize) -> usize {
        let (dx, dy) = OFFSETS[direction];
        (at as i32 + dy * CHUNK_TILES + dx) as usize
    }

    pub(super) fn costs(
        &self,
        source: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Box<[u32; CELLS]>> {
        self.flood(source, cancelled, false)
    }
    pub(super) fn costs_to(
        &self,
        source: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Box<[u32; CELLS]>> {
        self.flood(source, cancelled, true)
    }
    fn flood(
        &self,
        source: TileCoord,
        cancelled: &dyn Fn() -> bool,
        reverse: bool,
    ) -> Result<Box<[u32; CELLS]>> {
        let mut best = Box::new([u32::MAX; CELLS]);
        let start = index(source);
        if !self.open[start] {
            return Ok(best);
        }
        if self.flat {
            for (at, cost) in best.iter_mut().enumerate() {
                let (x, y) = (at as i32 % CHUNK_TILES, at as i32 / CHUNK_TILES);
                let (dx, dy) = (
                    (x - source.x.rem_euclid(CHUNK_TILES)).unsigned_abs(),
                    (y - source.y.rem_euclid(CHUNK_TILES)).unsigned_abs(),
                );
                *cost = dx.min(dy) * DIAGONAL_COST + dx.abs_diff(dy) * ORTHOGONAL_COST;
            }
            return Ok(best);
        }
        best[start] = 0;
        let mut heap = BinaryHeap::from([Reverse((0_u32, start))]);
        while let Some(Reverse((cost, at))) = heap.pop() {
            if cancelled() {
                return Err(EnvironmentPageError::Cancelled);
            }
            if best[at] != cost {
                continue;
            }
            let mut mask = if reverse {
                self.incoming[at]
            } else {
                self.outgoing[at]
            };
            while mask != 0 {
                let direction = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let next = Self::neighbor(at, direction);
                let (dx, dy) = OFFSETS[direction];
                // Mud belongs to the forward destination, even in a reverse flood.
                let step = terrain_cost(
                    dx != 0 && dy != 0,
                    self.mud[if reverse { at } else { next }],
                );
                let total = cost + step;
                if total < best[next] {
                    best[next] = total;
                    heap.push(Reverse((total, next)));
                }
            }
        }
        Ok(best)
    }

    pub(super) fn components(&self) -> (Labels, u16, Vec<(u16, u16)>) {
        if self.flat {
            return (Labels::Open, 1, Vec::new());
        }
        let mut labels = Box::new([0; CELLS]);
        let mut links = std::collections::BTreeSet::new();
        let count = if self.outgoing == self.incoming {
            // With reciprocal steps the first DFS would finish whole
            // components in seed order. Number them backwards just as the
            // reverse pass would, without computing that finishing order.
            let count = self.label_from(0..CELLS, &mut labels);
            for label in labels.iter_mut() {
                if *label != 0 {
                    *label = count + 1 - *label;
                }
            }
            count
        } else {
            // Directed diagonal cliff transitions require both Kosaraju passes.
            let count = self.label_from(self.finish_order().into_iter().rev(), &mut labels);
            for at in 0..CELLS {
                let mut mask = self.outgoing[at] & !self.incoming[at];
                while mask != 0 {
                    let next = Self::neighbor(at, mask.trailing_zeros() as usize);
                    mask &= mask - 1;
                    if labels[at] != labels[next] {
                        links.insert((labels[at], labels[next]));
                    }
                }
            }
            count
        };
        let labels = if count == 0 {
            Labels::Empty
        } else if count == 1 && self.open.iter().all(|open| *open) {
            Labels::Open
        } else {
            Labels::Tiles(labels)
        };
        (labels, count, links.into_iter().collect())
    }

    fn label_from(&self, seeds: impl Iterator<Item = usize>, labels: &mut [u16; CELLS]) -> u16 {
        let mut count = 0;
        let mut stack = Vec::new();
        for start in seeds {
            if !self.open[start] || labels[start] != 0 {
                continue;
            }
            count += 1;
            labels[start] = count;
            stack.push(start);
            while let Some(at) = stack.pop() {
                let mut mask = self.incoming[at];
                while mask != 0 {
                    let next = Self::neighbor(at, mask.trailing_zeros() as usize);
                    mask &= mask - 1;
                    if labels[next] == 0 {
                        labels[next] = count;
                        stack.push(next);
                    }
                }
            }
        }
        count
    }

    fn finish_order(&self) -> Vec<usize> {
        let mut seen = [false; CELLS];
        let mut order = Vec::new();
        let mut frames = Vec::new();
        for start in 0..CELLS {
            if !self.open[start] || seen[start] {
                continue;
            }
            seen[start] = true;
            frames.push((start, self.outgoing[start]));
            while let Some((at, mask)) = frames.pop() {
                if mask == 0 {
                    order.push(at);
                    continue;
                }
                frames.push((at, mask & (mask - 1)));
                let next = Self::neighbor(at, mask.trailing_zeros() as usize);
                if !seen[next] {
                    seen[next] = true;
                    frames.push((next, self.outgoing[next]));
                }
            }
        }
        order
    }
}

#[cfg(test)]
mod tests;
