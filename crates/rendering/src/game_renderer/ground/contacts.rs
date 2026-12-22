//! Construction sprites retain their native hotspot but clear the terrain
//! inside their own footprint, including the uphill side.
use super::{SceneGround, SceneTerrain, SceneUnit, foundation_bucket};
use crate::WorldKeyIndex;
use crate::game_renderer::world_sprites::bounds::building_half_extent;
use aoe_core::EntityId;
use std::collections::BTreeMap;

struct Footprint {
    id: EntityId,
    min: [f64; 2],
    max: [f64; 2],
    depth: f64,
}

pub(in crate::game_renderer) fn depths(
    units: &[SceneUnit],
    terrain: SceneGround<'_>,
) -> BTreeMap<EntityId, f64> {
    if terrain.is_empty() {
        return BTreeMap::new();
    }
    let mut keys = WorldKeyIndex::default();
    let mut buckets = Vec::<Vec<usize>>::new();
    let mut sites = Vec::new();
    for &unit in units {
        if unit.visual.ghost()
            || !(unit.kind.is_foundation() || unit.visual.construction_foundation())
        {
            continue;
        }
        let half = unit
            .visual
            .building_half_size()
            .unwrap_or_else(|| building_half_extent(unit, None));
        let min = [0, 1].map(|axis| unit.position[axis] - half[axis]);
        let max = [0, 1].map(|axis| unit.position[axis] + half[axis]);
        let lower = foundation_bucket(min);
        let upper = foundation_bucket(max);
        for y in lower[1]..=upper[1] {
            for x in lower[0]..=upper[0] {
                let bucket = keys.entry([x, y]);
                if bucket == buckets.len() {
                    buckets.push(Vec::new());
                }
                buckets[bucket].push(sites.len());
            }
        }
        sites.push(Footprint {
            id: unit.id,
            min,
            max,
            depth: f64::NEG_INFINITY,
        });
    }
    if sites.is_empty() {
        return BTreeMap::new();
    }
    match terrain {
        SceneGround::Tiles(tiles) => raise(&mut sites, &keys, &buckets, tiles),
        // Only the chunks under a site can raise it.
        SceneGround::Patches(patches) => {
            for patch in patches {
                if sites.iter().any(|site| patch.overlaps(site.min, site.max)) {
                    raise(&mut sites, &keys, &buckets, patch.tiles());
                }
            }
        }
    }
    sites
        .into_iter()
        .map(|site| (site.id, site.depth))
        .collect()
}

fn raise(
    sites: &mut [Footprint],
    keys: &WorldKeyIndex,
    buckets: &[Vec<usize>],
    terrain: &[SceneTerrain],
) {
    for tile in terrain
        .iter()
        .filter(|tile| tile.surface.water == 0 && !tile.surface.is_cliff())
    {
        let Some(bucket) = keys.get(foundation_bucket(tile.position)) else {
            continue;
        };
        for &index in &buckets[bucket] {
            let site = &mut sites[index];
            if (0..2).all(|axis| (site.min[axis]..site.max[axis]).contains(&tile.position[axis])) {
                let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
                for ([dx, dy], height) in corners
                    .into_iter()
                    .zip(tile.surface.corner_game_height_levels)
                {
                    let point = [tile.position[0] + dx, tile.position[1] + dy];
                    site.depth = site
                        .depth
                        .max(crate::ground_contact::depth(point, f64::from(height)) + 0.01);
                }
            }
        }
    }
}
