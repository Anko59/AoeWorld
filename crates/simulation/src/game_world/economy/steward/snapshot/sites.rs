//! The buildings Steward passes read, by player and map cell.
use super::steward_reads;
use crate::BuildingKind;
use aoe_core::{EntityId, PlayerId, SPATIAL_CHUNK_TILES, TileCoord, TileRect};
use std::collections::BTreeMap;

/// One building a domain's sweep may take: what `covers` reads, no more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Site {
    pub id: EntityId,
    pub kind: BuildingKind,
    pub footprint: TileRect,
}

/// A cell of the index: row first, so one range reads a row of a box.
pub(crate) type Cell = (i32, i32);

/// Every building of a kind the passes read (`steward_reads`), per player and
/// chunk-sized cell of its footprint's corner, ascending by id. A domain's
/// sweep reads the few cells under its box, each a contiguous run, instead of
/// looking every building of the player up in the building map. Kept by the
/// building events: placed, removed, conquered, upgraded to another kind.
#[derive(Debug, Default)]
pub(crate) struct Sites(BTreeMap<(PlayerId, Cell), Vec<Site>>);

/// The cell holding `tile`; a footprint is filed by its `min` corner.
pub(crate) fn cell(tile: TileCoord) -> Cell {
    (
        tile.y.div_euclid(SPATIAL_CHUNK_TILES),
        tile.x.div_euclid(SPATIAL_CHUNK_TILES),
    )
}

impl Sites {
    pub(crate) fn insert(&mut self, player: PlayerId, site: Site) {
        if !steward_reads(site.kind) {
            return;
        }
        let bucket = self
            .0
            .entry((player, cell(site.footprint.min)))
            .or_default();
        if let Err(at) = bucket.binary_search_by_key(&site.id, |s| s.id) {
            bucket.insert(at, site);
        }
    }

    pub(crate) fn remove(&mut self, player: PlayerId, id: EntityId, footprint: TileRect) {
        let key = (player, cell(footprint.min));
        let Some(bucket) = self.0.get_mut(&key) else {
            return;
        };
        if let Ok(at) = bucket.binary_search_by_key(&id, |s| s.id) {
            bucket.remove(at);
        }
        if bucket.is_empty() {
            self.0.remove(&key);
        }
    }

    /// The player's sites in cells `x0..=x1` of row `y`.
    pub(crate) fn row(
        &self,
        player: PlayerId,
        y: i32,
        x0: i32,
        x1: i32,
    ) -> impl Iterator<Item = (Cell, &[Site])> {
        self.0
            .range((player, (y, x0))..=(player, (y, x1)))
            .map(|(&(_, cell), sites)| (cell, sites.as_slice()))
    }

    #[cfg(test)]
    pub(crate) fn all(&self) -> Vec<(PlayerId, Site)> {
        let mut all: Vec<_> = self
            .0
            .iter()
            .flat_map(|(&(player, _), sites)| sites.iter().map(move |s| (player, *s)))
            .collect();
        all.sort_unstable_by_key(|(player, s)| (*player, s.id));
        all
    }
}

impl Sites {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{tree, vector};
        tree(&self.0) + self.0.values().map(vector).sum::<usize>()
    }
}
