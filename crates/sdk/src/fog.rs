//! What the slot remembers of the map's fog. The server sends the state of
//! the subscribed region; the SDK keeps older regions so a bot that moves its
//! view still knows what it explored.
use crate::model::Visibility;
use aoe_core::{TileCoord, TileRect};
use aoe_protocol::FogState;
use std::collections::{BTreeMap, BTreeSet};

const CHUNK: i32 = 32;

/// The last chunk a run of `visibility_memo` lookups read, and its remembered bits.
pub(crate) type ChunkMemo<'a> = Option<((i32, i32), Option<&'a [u8; 1024]>)>;

/// The server's strategic overview is 256 x 256 pixels over the whole map.
const OVERVIEW_AXIS: i64 = 256;

#[derive(Clone, Debug)]
pub struct FogMemory {
    region: Option<TileRect>,
    live: Vec<u8>,
    /// Explored chunks: 0 unexplored, 1 explored (never downgraded).
    explored: BTreeMap<(i32, i32), Box<[u8; 1024]>>,
    disabled: bool,
    overview: Vec<(u16, u8)>,
    /// Pixels of the strategic overview ever seen explored: the slot's whole
    /// map memory at coarse resolution, whatever window it subscribed to.
    overview_explored: Box<[u64; 65_536 / 64]>,
    size: (i32, i32),
}

impl Default for FogMemory {
    fn default() -> Self {
        Self {
            region: None,
            live: Vec::new(),
            explored: BTreeMap::new(),
            disabled: false,
            overview: Vec::new(),
            overview_explored: Box::new([0; 65_536 / 64]),
            size: (0, 0),
        }
    }
}

impl FogMemory {
    /// Chunk coordinates whose exact exploration gained any cells.
    pub(crate) fn apply(&mut self, fog: &FogState, size: (i32, i32)) -> BTreeSet<(i32, i32)> {
        self.disabled = fog.disabled;
        self.size = size;
        self.overview = fog.overview.clone();
        for (pixel, _) in &fog.overview {
            let index = usize::from(*pixel);
            self.overview_explored[index / 64] |= 1 << (index % 64);
        }
        if fog.disabled {
            self.region = Some(fog.region);
            self.live.clear();
            return BTreeSet::new();
        }
        let mut changed = BTreeSet::new();
        let width = fog.region.width();
        for (index, state) in fog.tiles.iter().enumerate() {
            if !matches!(*state, 1 | 2) {
                continue;
            }
            let x = fog.region.min.x + (index as i32 % width);
            let y = fog.region.min.y + (index as i32 / width);
            let chunk = (x.div_euclid(CHUNK), y.div_euclid(CHUNK));
            let bits = self
                .explored
                .entry(chunk)
                .or_insert_with(|| Box::new([0; 1024]));
            let bit = &mut bits[(y.rem_euclid(CHUNK) * CHUNK + x.rem_euclid(CHUNK)) as usize];
            if *bit == 0 {
                *bit = 1;
                changed.insert(chunk);
            }
        }
        self.region = Some(fog.region);
        self.live = fog.tiles.clone();
        changed
    }

    /// The region the last fog message covered.
    pub fn region(&self) -> Option<TileRect> {
        self.region
    }

    /// True when the server runs this match without fog of war.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Sparse 256x256 strategic overview: `(pixel index, 1 explored | 2 visible)`.
    pub fn overview(&self) -> &[(u16, u8)] {
        &self.overview
    }

    /// Build sites need tile-exact knowledge: an overview pixel may include
    /// unseen tiles. Older exact subscriptions remain usable after moving away.
    pub(crate) fn explored_exactly(&self, tile: TileCoord) -> bool {
        if self.disabled {
            return true;
        }
        self.exact_chunk((tile.x.div_euclid(CHUNK), tile.y.div_euclid(CHUNK)))
            .is_some_and(|bits| {
                bits[(tile.y.rem_euclid(CHUNK) * CHUNK + tile.x.rem_euclid(CHUNK)) as usize] != 0
            })
    }

    pub(crate) fn exact_chunk(&self, chunk: (i32, i32)) -> Option<&[u8; 1024]> {
        #[cfg(test)]
        crate::catalog::CHUNK_LOOKUPS.with(|n| n.set(n.get() + 1));
        self.explored.get(&chunk).map(Box::as_ref)
    }

    pub fn visibility(&self, tile: TileCoord) -> Visibility {
        self.visibility_memo(tile, &mut None)
    }

    /// Whether `visibility(tile)` is `Visible`. Only the live window says so:
    /// a tile outside it is remembered at best, and its chunk is not read.
    pub(crate) fn visible_now(&self, tile: TileCoord) -> bool {
        if self.disabled {
            return true;
        }
        self.region
            .filter(|region| region.contains(tile))
            .is_some_and(|region| {
                let index = (tile.y - region.min.y) * region.width() + (tile.x - region.min.x);
                self.live.get(index as usize) == Some(&2)
            })
    }

    /// `visibility` for tiles read in row order (as node ids run): `memo`
    /// keeps the last chunk's remembered bits, so a run of tiles in one chunk
    /// looks the chunk up once.
    pub(crate) fn visibility_memo<'a>(
        &'a self,
        tile: TileCoord,
        memo: &mut ChunkMemo<'a>,
    ) -> Visibility {
        if self.disabled {
            return Visibility::Visible;
        }
        // Inside the live window the tile-exact state is authoritative.
        if let Some(region) = self.region.filter(|region| region.contains(tile)) {
            let index = (tile.y - region.min.y) * region.width() + (tile.x - region.min.x);
            return match self.live.get(index as usize) {
                Some(2) => Visibility::Visible,
                Some(1) => Visibility::Explored,
                _ => Visibility::Unexplored,
            };
        }
        let chunk = (tile.x.div_euclid(CHUNK), tile.y.div_euclid(CHUNK));
        let bits = match *memo {
            Some((at, bits)) if at == chunk => bits,
            _ => {
                let bits = self.explored.get(&chunk).map(|bits| &**bits);
                *memo = Some((chunk, bits));
                bits
            }
        };
        let remembered = bits.is_some_and(|bits| {
            bits[(tile.y.rem_euclid(CHUNK) * CHUNK + tile.x.rem_euclid(CHUNK)) as usize] != 0
        });
        if remembered || self.overview_pixel_explored(tile) {
            Visibility::Explored
        } else {
            Visibility::Unexplored
        }
    }

    /// The overview pixel covering the middle of `tile`.
    fn overview_pixel(&self, tile: TileCoord) -> Option<usize> {
        let (width, height) = (i64::from(self.size.0), i64::from(self.size.1));
        if width <= 0 || height <= 0 || tile.x < 0 || tile.y < 0 {
            return None;
        }
        let pixel = |coordinate: i32, axis: i64| {
            (((2 * i64::from(coordinate) + 1) * OVERVIEW_AXIS) / (2 * axis)).min(OVERVIEW_AXIS - 1)
        };
        Some((pixel(tile.y, height) * OVERVIEW_AXIS + pixel(tile.x, width)) as usize)
    }

    fn overview_pixel_explored(&self, tile: TileCoord) -> bool {
        self.overview_pixel(tile)
            .is_some_and(|index| self.overview_explored[index / 64] & (1 << (index % 64)) != 0)
    }

    /// Skip unexplored words when collecting terrain for this seat.
    fn explored_pixels(&self) -> impl Iterator<Item = usize> + '_ {
        self.overview_explored
            .iter()
            .enumerate()
            .flat_map(|(word, &bits)| {
                let mut remaining = bits;
                std::iter::from_fn(move || {
                    if remaining == 0 {
                        return None;
                    }
                    let bit = remaining.trailing_zeros();
                    remaining &= remaining - 1;
                    Some(word * 64 + bit as usize)
                })
            })
    }

    #[cfg(test)]
    pub(crate) fn known_chunks_for_test(&self) -> Vec<(i32, i32)> {
        self.known_chunks()
    }

    /// Map chunks with explored or visible ground: from the live window and
    /// from the whole-map overview.
    pub(crate) fn known_chunks(&self) -> Vec<(i32, i32)> {
        let mut chunks = std::collections::BTreeSet::new();
        if let Some(region) = self.region {
            if self.disabled {
                return chunks_of(region);
            }
            let width = region.width();
            for (index, state) in self.live.iter().enumerate() {
                if *state != 0 {
                    let x = region.min.x + (index as i32 % width);
                    let y = region.min.y + (index as i32 / width);
                    chunks.insert((x.div_euclid(CHUNK), y.div_euclid(CHUNK)));
                }
            }
        }
        let (width, height) = (i64::from(self.size.0), i64::from(self.size.1));
        if width > 0 && height > 0 {
            for index in self.explored_pixels() {
                let (px, py) = ((index % 256) as i64, (index / 256) as i64);
                let span = |pixel: i64, axis: i64| {
                    let low = pixel * axis / OVERVIEW_AXIS;
                    let high =
                        (((pixel + 1) * axis + OVERVIEW_AXIS - 1) / OVERVIEW_AXIS).max(low + 1);
                    (low as i32, (high - 1).min(axis - 1) as i32)
                };
                let ((x0, x1), (y0, y1)) = (span(px, width), span(py, height));
                for cy in y0.div_euclid(CHUNK)..=y1.div_euclid(CHUNK) {
                    for cx in x0.div_euclid(CHUNK)..=x1.div_euclid(CHUNK) {
                        chunks.insert((cx, cy));
                    }
                }
            }
        }
        chunks.into_iter().collect()
    }
}

fn chunks_of(region: TileRect) -> Vec<(i32, i32)> {
    let mut chunks = Vec::new();
    for cy in region.min.y.div_euclid(CHUNK)..=(region.max.y - 1).div_euclid(CHUNK) {
        for cx in region.min.x.div_euclid(CHUNK)..=(region.max.x - 1).div_euclid(CHUNK) {
            chunks.push((cx, cy));
        }
    }
    chunks
}
