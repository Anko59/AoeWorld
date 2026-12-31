//! Occupied buildings by map cell: a domain's count of places reads the
//! shelters within its reach, not every one of the realm. A building never
//! moves, so only filling and emptying a garrison change this. Who owns it and
//! whether the domain covers it are read live. Derived: rebuilt as a load puts
//! the occupants back, so never saved or hashed.
use crate::GameWorld;
use crate::game_world::IdMap;
use aoe_core::{EntityId, TileCoord};
use std::collections::BTreeSet;

const CELL_TILES: i32 = 16;

/// A cell: row first, so one range reads a row of a box.
type Cell = (i32, i32);

fn cell(tile: TileCoord) -> Cell {
    (tile.y.div_euclid(CELL_TILES), tile.x.div_euclid(CELL_TILES))
}

#[derive(Debug, Default)]
pub(crate) struct Shelters {
    by_cell: BTreeSet<(i32, i32, EntityId)>,
    filed: IdMap<Cell>,
    /// Cumulative shelters the counts of places looked at.
    #[cfg(test)]
    pub(crate) looked: std::sync::atomic::AtomicU64,
}

impl Shelters {
    fn insert(&mut self, id: EntityId, corner: TileCoord) {
        let (row, column) = cell(corner);
        self.filed.insert(id, (row, column));
        self.by_cell.insert((row, column, id));
    }

    fn remove(&mut self, id: EntityId) {
        if let Some((row, column)) = self.filed.remove(&id) {
            self.by_cell.remove(&(row, column, id));
        }
    }

    /// Every occupied building whose footprint's `min` corner lies within
    /// `reach` tiles of `center` on both axes, and some just beyond.
    pub(super) fn near(
        &self,
        center: TileCoord,
        reach: i32,
    ) -> impl Iterator<Item = EntityId> + '_ {
        let (top, left) = cell(TileCoord::new(center.x - reach, center.y - reach));
        let (bottom, right) = cell(TileCoord::new(center.x + reach, center.y + reach));
        (top..=bottom).flat_map(move |row| {
            let first = (row, left, EntityId(0));
            let last = (row, right, EntityId(u32::MAX));
            self.by_cell.range(first..=last).map(|&(_, _, id)| id)
        })
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        crate::game_world::changes::memory::set(&self.by_cell) + self.filed.storage_bytes()
    }
}

impl GameWorld {
    /// Somebody went into `building`.
    pub(in crate::game_world) fn note_garrison_filled(&mut self, building: EntityId) {
        self.economy.occupied_garrisons.insert(building);
        if let Some(b) = self.economy.buildings.get(&building) {
            self.economy
                .stewards
                .shelters
                .insert(building, b.footprint.min);
        }
    }

    /// Nobody is left in `building`, or it has fallen.
    pub(in crate::game_world) fn note_garrison_emptied(&mut self, building: EntityId) {
        self.economy.occupied_garrisons.remove(&building);
        self.economy.stewards.shelters.remove(building);
    }
}
