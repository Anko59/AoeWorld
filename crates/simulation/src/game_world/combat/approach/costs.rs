//! Dense costs around the attacker. Long narrow paths can leave the window
//! in any direction, so the spill table uses the same keys as the full map.
use super::TileCoord;
use crate::game_world::movement_step::{CellHasher, tile_key};
use std::collections::HashMap;
use std::hash::BuildHasherDefault;

const SIDE: usize = 64;
const UNSEEN: u32 = u32::MAX;
// A new cost extends an already expanded path by at most one diagonal.
const _: () = assert!(super::MAX_ATTACK_SEARCH_TILES < u32::MAX as usize / 1448);

pub(super) struct Costs {
    min: TileCoord,
    near: [u32; SIDE * SIDE],
    far: HashMap<u64, u32, BuildHasherDefault<CellHasher>>,
    len: usize,
}

impl Costs {
    pub(super) fn new(origin: TileCoord) -> Self {
        let half = SIDE as i32 / 2;
        let mut costs = Self {
            min: TileCoord::new(origin.x - half, origin.y - half),
            near: [UNSEEN; SIDE * SIDE],
            far: HashMap::default(),
            len: 0,
        };
        costs.insert(origin, 0);
        costs
    }

    #[inline]
    fn index(&self, tile: TileCoord) -> Option<usize> {
        let x = (tile.x - self.min.x) as usize;
        let y = (tile.y - self.min.y) as usize;
        (x < SIDE && y < SIDE).then(|| y * SIDE + x)
    }

    #[inline]
    pub(super) fn get(&self, tile: TileCoord) -> u64 {
        let value = match self.index(tile) {
            Some(at) => self.near[at],
            None => self.far.get(&tile_key(tile)).copied().unwrap_or(UNSEEN),
        };
        u64::from(value)
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub(super) fn insert(&mut self, tile: TileCoord, cost: u64) {
        debug_assert!(cost < u64::from(UNSEEN));
        let slot = match self.index(tile) {
            Some(at) => &mut self.near[at],
            None => self.far.entry(tile_key(tile)).or_insert(UNSEEN),
        };
        self.len += usize::from(*slot == UNSEEN);
        *slot = cost as u32;
    }
}

/// Destination and both adjacent cardinals for a diagonal. Never
/// require the source to be free: a unit may be leaving a footprint.
pub(super) fn step_mask(dx: i32, dy: i32) -> u16 {
    let target = 1 << (4 + 3 * dy + dx);
    if dx == 0 || dy == 0 {
        target
    } else {
        target | (1 << (4 + dx)) | (1 << (4 + 3 * dy))
    }
}

pub(super) const NEIGHBOURS: [(i32, i32); 8] = [
    (0, -1),
    (-1, 0),
    (1, 0),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// The frontier orders by (estimated total, cost, y, x). Pack the same
/// lexicographic key into one word. A path has at most 1023 steps, so
/// both signed offsets fit in 11 bits and cost in eighths fits in 18.
/// The high 24 bits hold priority relative to the starting estimate.
/// Even with the sub-tile start, distance to a point or rectangle can
/// change by at most 2048 per step plus 2048 for centering the origin.
pub(super) struct Frontier {
    origin: TileCoord,
    base: u64,
    heap: std::collections::BinaryHeap<std::cmp::Reverse<u64>>,
}

const _: () = assert!(super::MAX_ATTACK_SEARCH_TILES <= 1024);
const BIAS: u64 = 1 << 23;

impl Frontier {
    pub(super) fn new(origin: TileCoord, base: u64) -> Self {
        let mut frontier = Self {
            origin,
            base,
            heap: Default::default(),
        };
        frontier.push(origin, 0, base);
        frontier
    }

    pub(super) fn len(&self) -> usize {
        self.heap.len()
    }

    #[inline]
    pub(super) fn push(&mut self, tile: TileCoord, cost: u64, priority: u64) {
        let x = (tile.x - self.origin.x + 1024) as u64;
        let y = (tile.y - self.origin.y + 1024) as u64;
        let rank = priority + BIAS - self.base;
        debug_assert!(rank < 1 << 24 && x < 2048 && y < 2048);
        debug_assert!(cost.is_multiple_of(8) && cost / 8 < 1 << 18);
        let key = (rank << 40) | ((cost / 8) << 22) | (y << 11) | x;
        self.heap.push(std::cmp::Reverse(key));
    }

    #[inline]
    pub(super) fn pop(&mut self) -> Option<(u64, TileCoord)> {
        let std::cmp::Reverse(key) = self.heap.pop()?;
        let x = self.origin.x + ((key & 2047) as i32 - 1024);
        let y = self.origin.y + (((key >> 11) & 2047) as i32 - 1024);
        Some((((key >> 22) & 0x3ffff) * 8, TileCoord::new(x, y)))
    }
}

#[cfg(test)]
mod tests;
