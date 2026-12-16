//! Browser boundaries are nearest-seat discs. Work still uses walking fields
//! and resource patches, so a displayed claim never opens a route.
use super::{field, holes};
use crate::{GameWorld, OfficeZone};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use std::collections::BTreeMap;

fn distance_squared(a: TileCoord, b: TileCoord) -> i64 {
    i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
}

pub(super) fn build(world: &GameWorld, sources: &BTreeMap<EntityId, TileRect>) -> Vec<OfficeZone> {
    let radius = i64::from(field::RADIUS);
    sources
        .iter()
        .map(|(&id, &origin)| {
            let center = field::center(origin);
            let rivals: Vec<_> = sources
                .iter()
                .map(|(&other, &rect)| (other, field::center(rect)))
                .filter(|&(other, at)| {
                    other != id && distance_squared(center, at) <= (2 * radius).pow(2)
                })
                .collect();
            let mut chunks = BTreeMap::new();
            let bounds = field::Field::bounds(world, origin);
            world.economy.walking.outline_tiles.fetch_add(
                (bounds.width() * bounds.height()) as u64,
                std::sync::atomic::Ordering::Relaxed,
            );
            for tile in field::tiles(bounds) {
                let mine = distance_squared(center, tile);
                if mine <= radius * radius
                    && rivals
                        .iter()
                        .all(|&(other, at)| (mine, id) < (distance_squared(at, tile), other))
                {
                    holes::insert(&mut chunks, tile);
                }
            }
            (id, chunks.into_iter().collect())
        })
        .collect()
}

impl GameWorld {
    /// Each tier partitions its own area, including blocked and unexplored
    /// tiles. Only the viewer's seats contribute, so this reveals no terrain.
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
        group.shapes(self, viewer)
    }
}
