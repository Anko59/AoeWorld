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
