//! Strategic memory only grows. Project a pixel onto the map once, when
//! the seat discovers it, even if it leaves and re-enters sight many times.
use super::{CHUNK, Chunk, OVERVIEW_AXIS};
use std::collections::BTreeSet;

// Eight rows of the 256 x 256 overview. A new village normally sees only
// one or two such strips. Keep direct access for resource lookups.
type Strip = [u64; 32];

#[derive(Clone, Debug, Default)]
pub(super) struct Overview {
    strips: [Option<Box<Strip>>; 32],
    pub(super) chunks: BTreeSet<Chunk>,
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
            self.chunks.clear();
            for index in 0..=u16::MAX {
                if self.contains(usize::from(index)) {
                    project(&mut self.chunks, index, size);
                }
            }
        }
        let before = self.chunks.len();
        for &(pixel, _) in pixels {
            let index = usize::from(pixel);
            let strip = self.strips[index / 2048].get_or_insert_default();
            let word = &mut strip[index / 64 % 32];
            let flag = 1 << (index % 64);
            if *word & flag == 0 {
                *word |= flag;
                project(&mut self.chunks, pixel, size);
            }
        }
        resized || self.chunks.len() != before
    }

    pub(super) fn storage_bytes(&self) -> usize {
        size_of::<Self>()
            + self.strips.iter().flatten().count() * size_of::<Strip>()
            + self.chunks.len() * size_of::<Chunk>()
    }
}

fn project(chunks: &mut BTreeSet<Chunk>, index: u16, (width, height): (i32, i32)) {
    if width <= 0 || height <= 0 {
        return;
    }
    // Both ends inclusive. A pixel straddling a seam needs both chunks.
    let span = |pixel: u16, axis: i32| {
        let start = i64::from(pixel) * i64::from(axis);
        let end = start + i64::from(axis) - 1;
        let chunk = |value| (value / OVERVIEW_AXIS) as i32 / CHUNK;
        chunk(start)..=chunk(end)
    };
    for x in span(index % 256, width) {
        for y in span(index / 256, height) {
            chunks.insert((x, y));
        }
    }
}
