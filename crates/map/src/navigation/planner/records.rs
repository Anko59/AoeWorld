//! Route searches usually stay close to the start of their current leg and
//! carry ordinary terrain costs. Pack these records in eight bytes per entry.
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Records {
    origin: TileCoord,
    compact: Map<LocalTile, u32>,
    // Distant coordinates and unusually high scores retain their full
    // precision. These entries count toward the same logical search budget.
    wide: Map<TileCoord, SearchRecord>,
}

impl Records {
    pub(super) fn new(origin: TileCoord) -> Self {
        Self {
            origin,
            compact: Map::default(),
            wide: Map::default(),
        }
    }

    pub(super) fn get(&self, tile: &TileCoord) -> Option<SearchRecord> {
        LocalTile::from_tile(*tile, self.origin)
            .and_then(|local| self.compact.get(&local))
            .map(|&record| SearchRecord::from_compact(record))
            .or_else(|| self.wide.get(tile).copied())
    }

    pub(super) fn contains_key(&self, tile: &TileCoord) -> bool {
        self.get(tile).is_some()
    }

    pub(super) fn insert(&mut self, tile: TileCoord, record: SearchRecord) {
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
        self.compact.len() + self.wide.len()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (TileCoord, SearchRecord)> + '_ {
        self.compact
            .iter()
            .map(|(&local, &value)| (local.tile(self.origin), SearchRecord::from_compact(value)))
            .chain(self.wide.iter().map(|(&tile, &value)| (tile, value)))
    }

    #[cfg(test)]
    pub(super) fn compact_len(&self) -> usize {
        self.compact.len()
    }
}
