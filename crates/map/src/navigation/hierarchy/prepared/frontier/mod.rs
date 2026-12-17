//! A component is expanded once in each direction. All entries with that
//! parent therefore arrive together, and only its own outgoing edges can
//! repeat an entry. Deduplicate locally before pushing into the min-heap.
use super::{Component, Key};
use aoe_core::TileCoord;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

type Entry = (i64, TileCoord, Option<Component>);

#[derive(Clone, Debug, Default)]
pub(super) struct Frontier(BinaryHeap<Reverse<Entry>>);

impl PartialEq for Frontier {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.ordered() == other.ordered()
    }
}
impl Eq for Frontier {}

impl Frontier {
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn first(&self) -> Option<&Entry> {
        self.0.peek().map(|Reverse(entry)| entry)
    }
    pub(super) fn pop_first(&mut self) -> Option<Entry> {
        self.0.pop().map(|Reverse(entry)| entry)
    }
    pub(super) fn start(&mut self, distance: i64, tile: TileCoord) {
        debug_assert!(self.is_empty());
        self.0.push(Reverse((distance, tile, None)));
    }
    pub(super) fn ordered(&self) -> Vec<Entry> {
        let mut entries: Vec<_> = self.0.iter().map(|e| e.0).collect();
        entries.sort_unstable();
        entries
    }

    /// Local links stay inside the chunk. A portal crosses at most one
    /// tile beyond it, including diagonals at either end of a border.
    pub(super) fn expand(
        &mut self,
        parent: Component,
        goal: TileCoord,
    ) -> impl FnMut(TileCoord) + '_ {
        const SIDE: usize = crate::CHUNK_TILES as usize + 2;
        let mut seen = [0u64; (SIDE * SIDE).div_ceil(64)];
        let (x, y): Key = parent.0;
        move |tile| {
            let col = (tile.x - x * crate::CHUNK_TILES + 1) as usize;
            let row = (tile.y - y * crate::CHUNK_TILES + 1) as usize;
            debug_assert!(col < SIDE && row < SIDE);
            let at = row * SIDE + col;
            let word = &mut seen[at / 64];
            let bit = 1 << (at % 64);
            if *word & bit == 0 {
                *word |= bit;
                self.0.push(Reverse((
                    super::squared_distance(tile, goal),
                    tile,
                    Some(parent),
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests;
