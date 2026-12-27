//! Strategic memory only grows. Project a pixel onto the map once, when
//! the seat discovers it, even if it leaves and re-enters sight many times.
use super::{CHUNK, Chunk, OVERVIEW_AXIS};
use std::collections::BTreeMap;

// Eight rows of the 256 x 256 overview. A new village normally sees only
// one or two such strips. Keep direct access for resource lookups.
type Strip = [u64; 32];

#[derive(Clone, Debug, Default)]
pub(super) struct Overview {
    strips: [Option<Box<Strip>>; 32],
    // Terrain requests sort by x, then y. A word holds 64 adjacent
    // chunks down one column, with no storage for untouched columns.
    columns: BTreeMap<(i32, i32), u64>,
    count: usize,
}

impl Overview {
    pub(super) fn contains(&self, index: usize) -> bool {
        self.strips[index / 2048]
            .as_ref()
            .is_some_and(|strip| strip[index / 64 % 32] & (1 << (index % 64)) != 0)
    }

    /// Whether there may be more terrain to request.
    pub(super) fn remember(
        &mut self,
        pixels: &[(u16, u8)],
        size: (i32, i32),
        resized: bool,
    ) -> bool {
        if resized {
            self.columns.clear();
            self.count = 0;
            for index in 0..=u16::MAX {
                if self.contains(usize::from(index)) {
                    self.project(index, size);
                }
            }
        }
        let before = self.count;
        for &(pixel, _) in pixels {
            let index = usize::from(pixel);
            let strip = self.strips[index / 2048].get_or_insert_default();
            let word = &mut strip[index / 64 % 32];
            let flag = 1 << (index % 64);
            if *word & flag == 0 {
                *word |= flag;
                self.project(pixel, size);
            }
        }
        resized || self.count != before
    }

    fn project(&mut self, index: u16, (width, height): (i32, i32)) {
        if width <= 0 || height <= 0 {
            return;
        }
        // Both ends inclusive. A pixel straddling a seam needs both chunks.
        let span = |pixel: u16, axis: i32| {
            let start = i64::from(pixel) * i64::from(axis);
            let end = start + i64::from(axis) - 1;
            let chunk = |value: i64| (value / OVERVIEW_AXIS) as i32 / CHUNK;
            chunk(start)..=chunk(end)
        };
        for x in span(index % 256, width) {
            for y in span(index / 256, height) {
                let word = self.columns.entry((x, y / 64)).or_default();
                let bit = 1_u64 << (y % 64);
                self.count += usize::from(*word & bit == 0);
                *word |= bit;
            }
        }
    }

    pub(super) fn chunks(&self) -> Vec<Chunk> {
        let mut keys = Vec::with_capacity(self.count);
        for (&(x, block), &word) in &self.columns {
            let mut bits = word;
            while bits != 0 {
                keys.push((x, block * 64 + bits.trailing_zeros() as i32));
                bits &= bits - 1;
            }
        }
        keys
    }

    pub(super) fn storage_bytes(&self) -> usize {
        size_of::<Self>()
            + self.strips.iter().flatten().count() * size_of::<Strip>()
            + self.columns.len() * (size_of::<Chunk>() + size_of::<u64>())
    }
}
