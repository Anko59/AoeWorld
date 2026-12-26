//! A high range sampled every twelve tiles, as in the 1,000:1 world.
//! It fits in one physical level, even though its slopes change direction.
use super::*;
use crate::{CompactChunk, MapRequest, MovementOutcome, WHOLE_WORLD_SIDE_METERS, find_path};
use std::collections::BTreeMap;

fn high_country() -> MapChunkGenerator {
    let mut terrain = relief(1, 28, |x, y| 5_700 + (x - y).abs() * 12);
    terrain.width_tiles = 192;
    Arc::make_mut(terrain.elevation.as_mut().unwrap()).compression = Ratio::new(1_000, 1).unwrap();
    terrain
}

#[test]
fn crests_and_cliff_faces_leave_the_same_routes_and_town_sites() {
    // At this altitude, both latitudes have snow everywhere. The region
    // gives the exact same source, rock rolls and forest reservations.
    let region = high_country().with_latitude(0, 0);
    let world = high_country().with_world_latitudes();
    let mut edges = BTreeMap::new();
    let mut levels = std::collections::BTreeSet::new();
    let (mut cliffs, mut ramps) = (0, 0);
    let request = MapRequest {
        requested_side_meters: WHOLE_WORLD_SIDE_METERS,
        ..MapRequest::default()
    };
    for y in 1..4 {
        for x in 1..4 {
            let plain = region.landscape_chunk_with_cancel(x, y, &|| false).unwrap();
            let scene = world.landscape_chunk_with_cancel(x, y, &|| false).unwrap();
            assert_eq!(
                CompactChunk::encode(&scene).unwrap().decode().unwrap(),
                scene
            );
            assert_eq!(plain.resources, scene.resources);
            for (original, tile) in plain.tiles.iter().zip(&scene.tiles) {
                let (before, after) = (original.terrain, tile.terrain);
                assert_eq!(before.game_height_level, 5);
                assert_eq!(before.surface.kind, SurfaceKind::Plateau);
                assert_eq!(before.game_height_level, after.game_height_level);
                assert_eq!(before.passable, after.passable);
                assert_eq!(before.water, after.water);
                assert_eq!(
                    before.geographic_height_centimeters,
                    after.geographic_height_centimeters
                );
                let corners = after.surface.corner_game_height_levels;
                assert!(
                    corners
                        .iter()
                        .all(|&h| h <= request.maximum_surface_level(5))
                );
                if after.surface.is_cliff() {
                    assert!(!before.passable);
                    assert_eq!(after.surface.kind, SurfaceKind::CliffLedge);
                    cliffs += 1;
                    continue;
                }
                ramps += usize::from(after.surface.kind == SurfaceKind::Ramp);
                for ((dx, dy), height) in [(0, 0), (1, 0), (1, 1), (0, 1)].into_iter().zip(corners)
                {
                    let vertex = (tile.tile.x + dx, tile.tile.y + dy);
                    assert_eq!(*edges.entry(vertex).or_insert(height), height);
                    levels.insert(height);
                }
            }
        }
    }
    assert!(levels.len() >= 6 && ramps > 2_000, "{levels:?}, {ramps}");
    assert!(cliffs > 10, "{cliffs}");
    let from = TileCoord::new(32, 96);
    let to = TileCoord::new(159, 96);
    let path = find_path(&region, from, to, 40_000);
    assert!(matches!(path, MovementOutcome::Path(_)));
    assert_eq!(find_path(&world, from, to, 40_000), path);
}

#[test]
fn corners_survive_chunk_edges_reverse_point_order_and_independent_workers() {
    let world = high_country().with_world_latitudes();
    let scene = world.landscape_chunk_with_cancel(2, 1, &|| false).unwrap();
    let worker = world.navigation_preparation_worker();
    let physical = worker.physical_chunk_with_cancel(2, 1, &|| false).unwrap();
    assert_eq!(scene.tiles, physical.tiles);
    for sample in scene.tiles.iter().rev() {
        let at = sample.tile;
        assert_eq!(world.tile_at(at), Some(sample.terrain));
        let surface = worker
            .landscape_surface_with_cancel(at, &|| false)
            .unwrap()
            .unwrap();
        assert_eq!(surface.tile, *sample);
        assert_eq!(
            worker.raster_surface_with_cancel(at, &|| false).unwrap(),
            Some(RasterSurface::from(&surface))
        );
    }
    assert_eq!(
        world.landscape_chunk_with_cancel(2, 1, &|| true),
        Err(EnvironmentPageError::Cancelled)
    );
}

#[test]
fn high_country_has_a_town_clearing_and_the_atlas_picks_level_ground() {
    let world = high_country().with_world_latitudes();
    let centre = (world.width_tiles() - 1) / 2;
    for y in centre - 2..=centre + 2 {
        for x in centre - 2..=centre + 2 {
            let at = TileCoord::new(x, y);
            let cell = world.walk_at_with_cancel(at, &|| false).unwrap().unwrap();
            assert!(
                cell.passable && cell.walkable_surface && cell.node.is_none(),
                "{at:?}"
            );
        }
    }

    // All dry land with no population pressure. A flat tile should win
    // the seat over a nearer slope, even though all centre levels match.
    let atlas = crate::ProvinceAtlas::generate(&world, 1, &|| false).unwrap();
    let seat = atlas.provinces.iter().max_by_key(|p| p.area).unwrap().seat;
    let town = world.tile_at(seat).unwrap();
    assert!(town.passable);
    assert_eq!(town.surface.kind, SurfaceKind::Plateau);
    let key = [101; 32];
    let bytes = atlas.encode(key).unwrap();
    assert_eq!(
        crate::ProvinceAtlas::decode(&bytes, key, world.width_tiles()).unwrap(),
        atlas
    );
}

#[test]
fn world_lowlands_and_unsourced_heights_are_unchanged() {
    for terrain in [
        relief(1, 13, |x, y| 100 + x + y),
        MapChunkGenerator::new([41; 32], 1, SIDE),
    ] {
        let world = terrain.with_world_latitudes();
        for sample in world
            .landscape_chunk_with_cancel(2, 2, &|| false)
            .unwrap()
            .tiles
        {
            assert_eq!(
                sample.terrain.surface,
                world.sample_base_tile(sample.tile).surface
            );
        }
    }
}
