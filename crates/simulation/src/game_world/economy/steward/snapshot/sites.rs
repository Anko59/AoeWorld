//! The buildings Steward passes read, by player and map cell.
use super::steward_reads;
use crate::BuildingKind;
use aoe_core::{EntityId, PlayerId, SPATIAL_CHUNK_TILES, TileCoord, TileRect};
use std::collections::{BTreeMap, BTreeSet};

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
pub(crate) struct Sites {
    by_cell: BTreeMap<(PlayerId, Cell), Vec<Site>>,
    /// Castles look for the closest foreign town, even a foundation.
    /// Two players can reserve the same spot.
    towns: BTreeSet<(TileCoord, PlayerId, EntityId)>,
}

fn center(rect: TileRect) -> TileCoord {
    TileCoord::new((rect.min.x + rect.max.x) / 2, (rect.min.y + rect.max.y) / 2)
}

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
            .by_cell
            .entry((player, cell(site.footprint.min)))
            .or_default();
        if let Err(at) = bucket.binary_search_by_key(&site.id, |s| s.id) {
            bucket.insert(at, site);
            if site.kind == BuildingKind::TownCenter {
                self.towns.insert((center(site.footprint), player, site.id));
            }
        }
    }

    pub(crate) fn remove(&mut self, player: PlayerId, id: EntityId, footprint: TileRect) {
        let key = (player, cell(footprint.min));
        let Some(bucket) = self.by_cell.get_mut(&key) else {
            return;
        };
        if let Ok(at) = bucket.binary_search_by_key(&id, |s| s.id) {
            let site = bucket.remove(at);
            if site.kind == BuildingKind::TownCenter {
                self.towns.remove(&(center(site.footprint), player, id));
            }
        }
        if bucket.is_empty() {
            self.by_cell.remove(&key);
        }
    }

    /// Town Centers in increasing horizontal distance, merging the two
    /// halves so a close town on either side can stop the search early.
    pub(crate) fn towns_from(
        &self,
        x: i32,
    ) -> impl Iterator<Item = (TileCoord, PlayerId, EntityId)> {
        let pivot = (TileCoord::new(x, i32::MIN), PlayerId(0), EntityId(0));
        let mut left = self.towns.range(..pivot).rev().copied().peekable();
        let mut right = self.towns.range(pivot..).copied().peekable();
        std::iter::from_fn(move || match (left.peek(), right.peek()) {
            (None, _) => right.next(),
            (_, None) => left.next(),
            (Some((a, ..)), Some((b, ..))) if a.x.abs_diff(x) < b.x.abs_diff(x) => left.next(),
            _ => right.next(),
        })
    }

    /// The player's sites in cells `x0..=x1` of row `y`.
    pub(crate) fn row(
        &self,
        player: PlayerId,
        y: i32,
        x0: i32,
        x1: i32,
    ) -> impl Iterator<Item = (Cell, &[Site])> {
        self.by_cell
            .range((player, (y, x0))..=(player, (y, x1)))
            .map(|(&(_, cell), sites)| (cell, sites.as_slice()))
    }

    #[cfg(test)]
    pub(crate) fn all(&self) -> Vec<(PlayerId, Site)> {
        let mut all: Vec<_> = self
            .by_cell
            .iter()
            .flat_map(|(&(player, _), sites)| sites.iter().map(move |s| (player, *s)))
            .collect();
        all.sort_unstable_by_key(|(player, s)| (*player, s.id));
        all
    }
}

impl Sites {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{set, tree, vector};
        tree(&self.by_cell) + self.by_cell.values().map(vector).sum::<usize>() + set(&self.towns)
    }
}
