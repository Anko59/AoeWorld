//! Distant claims use the same local labels until a wall, gate or bridge
//! changes. Only labels and edges persist. Every walk still starts at the
//! current seats, with the current targets and the current tie breakers.
use super::{AREA, Ground, LandBucket, RegionGround, Regions, field};
use crate::BuildingKind;
use aoe_core::{TileCoord, TileRect};
use std::collections::BTreeSet;

#[derive(Default, Debug)]
pub(in super::super) struct Atlas {
    regions: Option<Regions>,
    admitted: BTreeSet<TileCoord>,
    chunks: usize,
}

impl Atlas {
    pub(in super::super) fn invalidate(&mut self, area: TileRect) {
        if let Some(regions) = &mut self.regions {
            regions.invalidate(area.min, area.max);
        }
    }

    pub(in super::super) fn bytes(&self) -> usize {
        self.chunks * AREA * (size_of::<u16>() + size_of::<u16>())
    }

    pub(super) fn with(&mut self, ground: &Ground<'_>, query: impl FnOnce(&mut Regions)) {
        let config = ground.world.config;
        let regions = self.regions.get_or_insert_with(|| {
            Regions::new(config.width_tiles, config.height_tiles, LandBucket::Small)
        });
        // A gate can change owner without changing shape. Also compare
        // access when the next handover is another player's.
        let admitted = [BuildingKind::PalisadeGate, BuildingKind::StoneGate]
            .into_iter()
            .flat_map(|kind| ground.world.player_buildings_of(ground.player, kind))
            .filter(|b| b.is_complete() && !b.gate_locked)
            .flat_map(|b| field::tiles(b.footprint))
            .collect::<BTreeSet<_>>();
        for &tile in self.admitted.symmetric_difference(&admitted) {
            regions.invalidate(tile, TileCoord::new(tile.x + 1, tile.y + 1));
        }
        self.admitted = admitted;
        query(regions);
        // A chunk is kept once, so the map bounds what is kept. Dropping
        // all of it at a smaller size made every later handover on a large
        // map label the same ground again.
        self.chunks = regions.loaded_chunks();
        if !ground.available() {
            *self = Self::default();
        }
    }
}
