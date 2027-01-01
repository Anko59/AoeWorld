//! Route searches usually stay close to the start of their current leg and
//! carry ordinary terrain costs. Nearby rows store just the packed score and edge.
use super::{memo::Map, search::SearchRecord};
use aoe_core::TileCoord;
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct LocalTile {
    x: i16,
    y: i16,
}

impl LocalTile {
    fn from_tile(tile: TileCoord, origin: TileCoord) -> Option<Self> {
        Some(Self {
            x: i16::try_from(tile.x.wrapping_sub(origin.x)).ok()?,
            y: i16::try_from(tile.y.wrapping_sub(origin.y)).ok()?,
        })
    }

    fn tile(self, origin: TileCoord) -> TileCoord {
        TileCoord::new(
            origin.x.wrapping_add(i32::from(self.x)),
            origin.y.wrapping_add(i32::from(self.y)),
        )
    }
}

impl Hash for LocalTile {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Mix each axis into the bucket bits, as the full tile keys do.
        state.write_i32(i32::from(self.x));
        state.write_i32(i32::from(self.y));
    }
}

// Most visits probe neighbours close to the start, often repeatedly.
// One direct row per y avoids hashing these probes. Allocate a row only
// on first use, so even an unfinished planner with one tile stays small.
// Compact records use ordinals 0..=8 in the top four bits.
const EMPTY: u32 = u32::MAX;
const SIDE: usize = 64;
const HALF: i32 = SIDE as i32 / 2;
type Row = [u32; SIDE];

#[inline]
fn nearby(tile: TileCoord, origin: TileCoord) -> Option<(usize, usize)> {
    let x = tile.x.wrapping_sub(origin.x).wrapping_add(HALF) as usize;
    let y = tile.y.wrapping_sub(origin.y).wrapping_add(HALF) as usize;
    (x < SIDE && y < SIDE).then_some((x, y))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Records {
    origin: TileCoord,
    rows: Box<[Option<Box<Row>>; SIDE]>,
    near_len: usize,
    compact: Map<LocalTile, u32>,
    // Distant coordinates and unusually high scores retain their full
    // precision. These entries count toward the same logical search budget.
    wide: Map<TileCoord, SearchRecord>,
}

impl Records {
    pub(super) fn new(origin: TileCoord) -> Self {
        Self {
            origin,
            rows: Box::new(std::array::from_fn(|_| None)),
            near_len: 0,
            compact: Map::default(),
            wide: Map::default(),
        }
    }

    #[inline]
    pub(super) fn get(&self, tile: &TileCoord) -> Option<SearchRecord> {
        if let Some((x, y)) = nearby(*tile, self.origin) {
            if let Some(row) = &self.rows[y]
                && row[x] != EMPTY
            {
                return Some(SearchRecord::from_compact(row[x]));
            }
        } else if let Some(local) = LocalTile::from_tile(*tile, self.origin)
            && let Some(&record) = self.compact.get(&local)
        {
            return Some(SearchRecord::from_compact(record));
        }
        if self.wide.is_empty() {
            None
        } else {
            self.wide.get(tile).copied()
        }
    }

    pub(super) fn contains_key(&self, tile: &TileCoord) -> bool {
        self.get(tile).is_some()
    }

    pub(super) fn insert(&mut self, tile: TileCoord, record: SearchRecord) {
        if let Some((x, y)) = nearby(tile, self.origin) {
            if let Some(code) = record.compact() {
                debug_assert_ne!(code, EMPTY);
                let row = self.rows[y].get_or_insert_with(|| Box::new([EMPTY; SIDE]));
                self.near_len += usize::from(row[x] == EMPTY);
                row[x] = code;
                if !self.wide.is_empty() {
                    self.wide.remove(&tile);
                }
            } else {
                if let Some(row) = &mut self.rows[y]
                    && row[x] != EMPTY
                {
                    row[x] = EMPTY;
                    self.near_len -= 1;
                    if row.iter().all(|&code| code == EMPTY) {
                        self.rows[y] = None;
                    }
                }
                self.wide.insert(tile, record);
            }
            return;
        }
        let local = LocalTile::from_tile(tile, self.origin);
        if let (Some(local), Some(compact)) = (local, record.compact()) {
            self.wide.remove(&tile);
            self.compact.insert(local, compact);
        } else {
            if let Some(local) = local {
                self.compact.remove(&local);
            }
            self.wide.insert(tile, record);
        }
    }

    pub(super) fn len(&self) -> usize {
        self.near_len + self.compact.len() + self.wide.len()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (TileCoord, SearchRecord)> + '_ {
        let origin = self.origin;
        let near = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(y, row)| Some((y, row.as_deref()?)))
            .flat_map(move |(y, row)| {
                row.iter()
                    .enumerate()
                    .filter(|(_, code)| **code != EMPTY)
                    .map(move |(x, &code)| {
                        let tile = TileCoord::new(
                            origin.x.wrapping_add(x as i32 - HALF),
                            origin.y.wrapping_add(y as i32 - HALF),
                        );
                        (tile, SearchRecord::from_compact(code))
                    })
            });
        near.chain(
            self.compact.iter().map(|(&local, &value)| {
                (local.tile(self.origin), SearchRecord::from_compact(value))
            }),
        )
        .chain(self.wide.iter().map(|(&tile, &value)| (tile, value)))
    }
}

#[cfg(test)]
impl Records {
    pub(super) fn allocated_rows(&self) -> usize {
        self.rows.iter().flatten().count()
    }
}
