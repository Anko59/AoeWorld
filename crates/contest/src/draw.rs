//! Seeded choices, and the ground around a place.
use aoe_core::TileCoord;
use std::collections::{BTreeSet, VecDeque};

/// SplitMix64: a fixed sequence for a seed.
pub(crate) struct Mix(u64);

impl Mix {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(crate) fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(crate) fn below(&mut self, end: usize) -> usize {
        (self.draw() % end.max(1) as u64) as usize
    }

    pub(crate) fn shuffle<T>(&mut self, items: &mut [T]) {
        for at in (1..items.len()).rev() {
            items.swap(at, self.below(at + 1));
        }
    }
}

/// Up to `count` tiles joined to `anchor` over `open` ground, nearest first.
pub(crate) fn fill(
    open: impl Fn(TileCoord) -> bool,
    anchor: TileCoord,
    count: usize,
    limit: i32,
) -> Vec<TileCoord> {
    let mut places = Vec::new();
    let mut seen = BTreeSet::from([anchor]);
    let mut queue = VecDeque::from([anchor]);
    while let Some(tile) = queue.pop_front() {
        if places.len() == count {
            break;
        }
        if !open(tile) {
            continue;
        }
        places.push(tile);
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            let away = (next.x - anchor.x).abs().max((next.y - anchor.y).abs());
            if away <= limit && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    places
}
