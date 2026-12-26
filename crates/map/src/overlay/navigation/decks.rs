//! A bridge chunk shares one dense page of direction bits. A swept body
//! needs a 3×3 window, almost always within one page. No pages for land.
use super::{CHUNK_TILES, ResourceOverlay, TileCoord, key};
use std::sync::Arc;

const EDGE: usize = CHUNK_TILES as usize;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Decks {
    count: u16,
    cells: Option<Arc<[u16; EDGE * EDGE]>>,
}

fn offset(tile: TileCoord) -> usize {
    tile.y.rem_euclid(CHUNK_TILES) as usize * EDGE + tile.x.rem_euclid(CHUNK_TILES) as usize
}

impl Decks {
    pub(super) fn is_empty(&self) -> bool {
        self.cells.is_none()
    }

    #[inline]
    pub(super) fn mask(&self, tile: TileCoord) -> Option<u16> {
        let value = self.cells.as_ref()?[offset(tile)];
        (value != 0).then_some(value)
    }

    pub(super) fn toggle(&mut self, tile: TileCoord, mask: u16) {
        // The middle cell of a valid span always has a predecessor
        // and a successor. Zero therefore denotes empty ground.
        debug_assert_ne!(mask, 0);
        let page = self.cells.get_or_insert_with(|| Arc::new([0; EDGE * EDGE]));
        let entry = &mut Arc::make_mut(page)[offset(tile)];
        if *entry == 0 {
            *entry = mask;
            self.count += 1;
        } else {
            *entry = 0;
            self.count -= 1;
            if self.count == 0 {
                self.cells = None;
            }
        }
    }
}

impl ResourceOverlay {
    pub(crate) fn bridge_stamp(&self) -> [u8; 32] {
        self.navigation_state.snapshot.bridge_stamp
    }

    /// Every deck tile with each tile its deck leads to, chunk by chunk.
    pub(crate) fn deck_steps(&self) -> impl Iterator<Item = (TileCoord, TileCoord)> + '_ {
        let snapshot = &self.navigation_state.snapshot;
        let decks = snapshot.bridge_chunks.keys.iter().flat_map(move |&(x, y)| {
            let page = snapshot
                .chunk((x, y))
                .and_then(|chunk| chunk.bridges.cells.as_deref());
            page.into_iter()
                .flatten()
                .enumerate()
                .map(move |(at, &mask)| {
                    let (column, row) = ((at % EDGE) as i32, (at / EDGE) as i32);
                    let tile = TileCoord::new(x * CHUNK_TILES + column, y * CHUNK_TILES + row);
                    (tile, mask)
                })
        });
        decks.flat_map(|(tile, mask)| {
            // The bits of `bridges.rs`'s directions, row by row around the tile.
            (0..9)
                .filter(move |bit| mask & (1_u16 << bit) != 0)
                .map(move |bit| {
                    let next = TileCoord::new(tile.x + bit % 3 - 1, tile.y + bit / 3 - 1);
                    (tile, next)
                })
        })
    }

    /// Connection masks in row-major order, centred on `tile`. Zero
    /// denotes a non-deck cell. A bank may still have a deck beside it.
    pub fn deck_window(&self, tile: TileCoord) -> Option<[u16; 9]> {
        let snapshot = &self.navigation_state.snapshot;
        if snapshot.bridge_tiles == 0 {
            return None;
        }
        let inside = |n: i32| (1..CHUNK_TILES - 1).contains(&n.rem_euclid(CHUNK_TILES));
        let masks = if inside(tile.x) && inside(tile.y) {
            let cells = snapshot.bridge_chunk(key(tile))?.bridges.cells.as_ref()?;
            let i = offset(tile) - 1;
            let mut out = [0; 9];
            out[..3].copy_from_slice(&cells[i - EDGE..i - EDGE + 3]);
            out[3..6].copy_from_slice(&cells[i..i + 3]);
            out[6..].copy_from_slice(&cells[i + EDGE..i + EDGE + 3]);
            out
        } else {
            if !self.bridge_near(tile) {
                return None;
            }
            std::array::from_fn(|i| {
                let at = TileCoord::new(tile.x + (i % 3) as i32 - 1, tile.y + (i / 3) as i32 - 1);
                self.bridge_connections(at).unwrap_or_default()
            })
        };
        masks.iter().any(|&v| v != 0).then_some(masks)
    }
}
