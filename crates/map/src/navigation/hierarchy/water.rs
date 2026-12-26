//! Static water of a prepared package: each chunk keeps its physical water
//! kind and its 4-connected navigable components as runs; the snapshot joins
//! the components across chunk borders once, when it is installed, into
//! water bodies. A ship's diagonal step needs both corners wet, so
//! 4-connectivity is exactly ship connectivity on the base water. Overlays
//! (docks, bridges, blocked shore tiles) only remove wet tiles: two tiles in
//! different bodies can never be joined by them.
use super::*;
use crate::WaterKind;

/// One row-major run of tiles ending (exclusive) at `end`. `label` is the
/// chunk-local component (1-based) of navigable water, 0 on dry tiles.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct WaterRun {
    pub(super) end: u16,
    pub(super) label: u16,
    pub(super) kind: u8,
}

pub(super) const KIND_COUNT: u8 = 5;

pub(super) fn kind_code(kind: WaterKind) -> u8 {
    match kind {
        WaterKind::None => 0,
        WaterKind::Shallow => 1,
        WaterKind::Lake => 2,
        WaterKind::River => 3,
        WaterKind::Ocean => 4,
    }
}

pub(super) fn kind_of(code: u8) -> WaterKind {
    [
        WaterKind::None,
        WaterKind::Shallow,
        WaterKind::Lake,
        WaterKind::River,
        WaterKind::Ocean,
    ][usize::from(code.min(KIND_COUNT - 1))]
}

/// The water runs of one chunk, from the generator's physical water.
pub(super) fn chunk_runs(
    generator: &MapChunkGenerator,
    key: Key,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Box<[WaterRun]>, u16)> {
    let mut kinds = [0u8; grid::CELLS];
    for (at, kind) in kinds.iter_mut().enumerate() {
        *kind = generator
            .water_at_with_cancel(grid::tile(key, at), cancelled)?
            .map_or(0, kind_code);
    }
    let mut labels = [0u16; grid::CELLS];
    let mut components = 0u16;
    let mut stack = Vec::new();
    for start in 0..grid::CELLS {
        if kinds[start] == 0 || labels[start] != 0 {
            continue;
        }
        components += 1;
        labels[start] = components;
        stack.push(start);
        while let Some(at) = stack.pop() {
            let (x, y) = (at % CHUNK_TILES as usize, at / CHUNK_TILES as usize);
            let side = CHUNK_TILES as usize;
            let neighbours = [
                (x > 0).then(|| at - 1),
                (x + 1 < side).then(|| at + 1),
                (y > 0).then(|| at - side),
                (y + 1 < side).then(|| at + side),
            ];
            for next in neighbours.into_iter().flatten() {
                if kinds[next] != 0 && labels[next] == 0 {
                    labels[next] = components;
                    stack.push(next);
                }
            }
        }
    }
    let mut runs: Vec<WaterRun> = Vec::new();
    for at in 0..grid::CELLS {
        let (label, kind) = (labels[at], kinds[at]);
        match runs.last_mut() {
            Some(last) if last.label == label && last.kind == kind => last.end = at as u16 + 1,
            _ => runs.push(WaterRun {
                end: at as u16 + 1,
                label,
                kind,
            }),
        }
    }
    Ok((runs.into_boxed_slice(), components))
}

/// The local label of tile `at` in row-major runs.
pub(super) fn run_at(runs: &[WaterRun], at: usize) -> Option<WaterRun> {
    runs.get(runs.partition_point(|run| usize::from(run.end) <= at))
        .copied()
}

const SIDE: usize = CHUNK_TILES as usize;

/// The labels on a chunk's four borders: north and south rows, west and
/// east columns, each indexed along the border.
struct Borders {
    north: [u16; SIDE],
    south: [u16; SIDE],
    west: [u16; SIDE],
    east: [u16; SIDE],
}

impl Borders {
    fn of(runs: impl Iterator<Item = WaterRun>) -> Self {
        let mut borders = Self {
            north: [0; SIDE],
            south: [0; SIDE],
            west: [0; SIDE],
            east: [0; SIDE],
        };
        let mut start = 0usize;
        for run in runs {
            let end = usize::from(run.end);
            if run.label != 0 {
                for at in start.min(SIDE)..end.min(SIDE) {
                    borders.north[at] = run.label;
                }
                for at in start.max(grid::CELLS - SIDE)..end.max(grid::CELLS - SIDE) {
                    borders.south[at - (grid::CELLS - SIDE)] = run.label;
                }
                for row in start / SIDE..=(end - 1) / SIDE {
                    let (west, east) = (row * SIDE, row * SIDE + SIDE - 1);
                    if (start..end).contains(&west) {
                        borders.west[row] = run.label;
                    }
                    if (start..end).contains(&east) {
                        borders.east[row] = run.label;
                    }
                }
            }
            start = end;
        }
        borders
    }
}

/// Water bodies (or lands) of a whole snapshot: chunk `at`'s component `label`
/// is body `roots[first[at] + label - 1]`.
#[derive(Debug, Default)]
pub(super) struct Bodies {
    first: Vec<u32>,
    roots: Vec<u32>,
}

pub(super) fn find(parents: &mut [u32], mut at: u32) -> u32 {
    while parents[at as usize] != at {
        let parent = parents[at as usize];
        parents[at as usize] = parents[parent as usize];
        at = parent;
    }
    at
}

impl Bodies {
    /// Joins every chunk's components with its west and north neighbours'.
    /// `chunk(at)` gives the component count and runs of chunk `at`, row-major.
    pub(super) fn build<I: Iterator<Item = WaterRun>>(
        side: usize,
        chunk: impl Fn(usize) -> (u16, I),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self> {
        let mut first = Vec::with_capacity(side * side + 1);
        let mut total = 0u32;
        for at in 0..side * side {
            first.push(total);
            total = total
                .checked_add(u32::from(chunk(at).0))
                .ok_or(EnvironmentPageError::Invalid)?;
        }
        first.push(total);
        let mut parents: Vec<u32> = (0..total).collect();
        let mut above: Vec<[u16; SIDE]> = vec![[0; SIDE]; side];
        for y in 0..side {
            if cancelled() {
                return Err(EnvironmentPageError::Cancelled);
            }
            let mut west: Option<(usize, [u16; SIDE])> = None;
            for (x, south) in above.iter_mut().enumerate() {
                let at = y * side + x;
                let borders = Borders::of(chunk(at).1);
                let mut join = |mine: &[u16; SIDE], theirs: &[u16; SIDE], other: usize| {
                    for (&a, &b) in mine.iter().zip(theirs) {
                        if a != 0 && b != 0 {
                            let a = find(&mut parents, first[at] + u32::from(a) - 1);
                            let b = find(&mut parents, first[other] + u32::from(b) - 1);
                            let (low, high) = (a.min(b), a.max(b));
                            parents[high as usize] = low;
                        }
                    }
                };
                if let Some((other, east)) = &west {
                    join(&borders.west, east, *other);
                }
                if y > 0 {
                    join(&borders.north, south, at - side);
                }
                *south = borders.south;
                west = Some((at, borders.east));
            }
        }
        Ok(Self::joined(first, parents))
    }

    /// Bodies from each chunk's first component and the joined components.
    pub(super) fn joined(first: Vec<u32>, mut parents: Vec<u32>) -> Self {
        for at in 0..parents.len() {
            parents[at] = find(&mut parents, at as u32);
        }
        Self {
            first,
            roots: parents,
        }
    }

    pub(super) fn body(&self, at: usize, label: u16) -> Option<u32> {
        if label == 0 {
            return None;
        }
        let index = *self.first.get(at)? as usize + usize::from(label) - 1;
        (index < *self.first.get(at + 1)? as usize).then(|| self.roots[index])
    }

    pub(super) fn heap_bytes(&self) -> usize {
        (self.first.capacity() + self.roots.capacity()) * size_of::<u32>()
    }
}

impl MapChunkGenerator {
    /// The physical water kind of `tile` from the installed package snapshot,
    /// without sampling the environment; `None` without a snapshot or outside it.
    #[inline]
    pub(crate) fn static_water(&self, tile: TileCoord) -> Option<WaterKind> {
        self.static_navigation()
            .get()?
            .water(tile)
            .map(|run| kind_of(run.kind))
    }

    /// The water body of `tile` from the installed package snapshot: `None`
    /// without a snapshot, `Some(None)` on a tile no ship can float on. Two
    /// tiles in different bodies are never connected for ships, whatever the
    /// overlay; tiles in one body may still be cut apart by docks or bridges.
    pub fn static_water_body(&self, tile: TileCoord) -> Option<Option<u32>> {
        let snapshot = self.static_navigation().get()?;
        let width = self.width_tiles();
        if tile.x < 0 || tile.y < 0 || tile.x >= width || tile.y >= width {
            return Some(None);
        }
        snapshot.water_body(tile)
    }
}
