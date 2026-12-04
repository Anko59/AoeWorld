//! Materialize the current ownership raster only when a browser needs it.
use super::{Walking, field, holes};
use crate::{GameWorld, OfficeZone, OfficeZoneChunk};
use aoe_core::PlayerId;
use std::collections::BTreeMap;
use std::sync::Arc;

impl Walking {
    pub(super) fn build_shape(&self, index: usize, fill_clearings: bool) -> Arc<[OfficeZoneChunk]> {
        let (office, _) = self.sources[index];
        let active = &self.fields[index].active;
        let bounds = active.field.terrain.bounds;
        let walking = field::tiles(bounds)
            .zip(self.owned(index))
            .filter_map(|(tile, owned)| owned.then_some(tile));
        // A whole patch can belong to the office even beyond the walk budget.
        let outlying = self
            .patch_owners
            .winning_tiles(office, &active.claims)
            .filter(|&tile| !bounds.contains(tile));
        let clearings = self
            .clearings
            .iter()
            .flat_map(|rows| rows.iter())
            .filter_map(|(&tile, &owner)| (owner == office).then_some(tile));
        let mut chunks = BTreeMap::new();
        for tile in walking.chain(outlying).chain(clearings) {
            holes::insert(&mut chunks, tile);
        }
        if fill_clearings {
            holes::fill(&mut chunks, |tile| self.raw_owner(tile).is_none(), |_| {});
        }
        chunks.into_iter().collect()
    }
}

impl GameWorld {
    /// The published walking ownership for this viewer's active offices. The
    /// temporary membership fallback has no geometry to show.
    pub fn office_zones(
        &self,
        viewer: PlayerId,
        vassal: bool,
    ) -> impl Iterator<Item = OfficeZone> + '_ {
        let cache = &self.economy.walking;
        let group = if vassal {
            &cache.vassals
        } else {
            &cache.stewards
        };
        group
            .shapes(viewer, !vassal)
            .filter(|(_, shape)| !shape.is_empty())
    }
}
