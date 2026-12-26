//! A high range sampled every twelve tiles, as in the 1,000:1 world.
//! It fits in one physical level, even though its slopes change direction.
use super::*;
use crate::{
    CompactChunk, DecorationFamily, MapRequest, MovementOutcome, WHOLE_WORLD_SIDE_METERS, find_path,
};
use std::collections::BTreeMap;

fn high_country() -> MapChunkGenerator {
    range_at(5_700)
}

fn range_at(meters: i32) -> MapChunkGenerator {
    let mut terrain = relief(1, 28, |x, y| meters + (x - y).abs() * 12);
    terrain.width_tiles = 192;
    Arc::make_mut(terrain.elevation.as_mut().unwrap()).compression = Ratio::new(1_000, 1).unwrap();
    terrain
}

#[test]
fn crests_leave_the_same_routes_and_town_sites() {
    // So high, even level ground at the equator has snow, and only steep faces
    // of the world map show rock. The region has the exact same source, rock
    // rolls and forest reservations, and no ridges.
    let region = range_at(8_700).with_latitude(0, 0);
    let world = range_at(8_700).with_world_latitudes();
    let mut edges = BTreeMap::new();
    let mut levels = std::collections::BTreeSet::new();
    let (mut ramps, mut blocked) = (0, 0);
    let request = MapRequest {
        requested_side_meters: WHOLE_WORLD_SIDE_METERS,
        ..MapRequest::default()
    };
    let mountains: Vec<TileCoord> = (0..36)
        .flat_map(|at| {
            let chunk = world.landscape_chunk_with_cancel(at % 6, at / 6, &|| false);
            chunk.unwrap().decorations
        })
        .filter(|d| d.family == DecorationFamily::Mountain)
        .map(|d| d.tile)
        .collect();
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
                assert_eq!(before.game_height_level, 8);
                assert_eq!(before.surface.kind, SurfaceKind::Plateau);
                assert_eq!(before.game_height_level, after.game_height_level);
                // Mountains, and the rocks of bare faces, block more than the region.
                blocked += i32::from(before.passable && !after.passable);
                // Only the loose rocks a group of mountains gathered are gone.
                let at = tile.tile;
                assert!(
                    before.passable
                        || !after.passable
                        || mountains
                            .iter()
                            .any(|m| (m.x - at.x).abs().max((m.y - at.y).abs()) <= 22),
                    "{at:?} opened far from every mountain"
                );
                assert_eq!(before.water, after.water);
                assert_eq!(
                    before.geographic_height_centimeters,
                    after.geographic_height_centimeters
                );
                let corners = after.surface.corner_game_height_levels;
                assert!(
                    corners
                        .iter()
                        .all(|&h| h <= request.maximum_surface_level(8))
                );
                // Rocks lie on the slope: no wall of their own under them.
                assert_ne!(after.surface.kind, SurfaceKind::CliffLedge);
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
    assert!(blocked > 0, "no mountain in nine chunks");
    assert!(
        blocked * 8 < 9 * 32 * 32,
        "{blocked} tiles more are blocked"
    );
    // Mountains stand in the way of some routes. None is cut off, none is a
    // quarter longer, and all together cost at most a hundredth more than
    // without them. The map without mountains alone chooses the ends; where a
    // mountain covers one, the march starts or ends beside it.
    let open = |map: &MapChunkGenerator, at| map.tile_at(at).is_some_and(|tile| tile.passable);
    let ends = |x: i32| {
        (40..156)
            .step_by(12)
            .map(move |y| TileCoord::new(x, y))
            .filter(|&at| open(&region, at))
            .collect::<Vec<_>>()
    };
    let beside = |at: TileCoord| {
        (0..=5_i32)
            .flat_map(|r| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (r, dx, dy))))
            .filter(|&(r, dx, dy)| dx.abs().max(dy.abs()) == r)
            .map(|(_, dx, dy)| TileCoord::new(at.x + dx, at.y + dy))
            .find(|&near| open(&region, near) && open(&world, near))
            .unwrap_or_else(|| panic!("no open ground beside {at:?}"))
    };
    let (mut routes, mut before, mut after) = (0, 0, 0);
    let mut searched = [0_u64; 2];
    for (from, to) in ends(34).into_iter().zip(ends(157).into_iter().rev()) {
        let (from, to) = (beside(from), beside(to));
        let MovementOutcome::Path(plain) = find_path(&region, from, to, 40_000) else {
            panic!("{from:?} to {to:?} is closed without mountains");
        };
        let MovementOutcome::Path(way) = find_path(&world, from, to, 40_000) else {
            panic!("mountains close the way from {from:?} to {to:?}");
        };
        assert!(
            way.cost * 4 <= plain.cost * 5,
            "{from:?} to {to:?}: {} for {}",
            way.cost,
            plain.cost
        );
        routes += 1;
        before += plain.cost;
        after += way.cost;
        for (work, map) in searched.iter_mut().zip([&region, &world]) {
            *work += u64::from(search_work(map, from, to));
        }
    }
    assert!(routes >= 5, "{routes} routes");
    assert!(after * 100 <= before * 101, "{after} for {before}");
    eprintln!("searched tiles without and with mountains: {searched:?}");
    assert!(searched[1] * 5 <= searched[0] * 6, "{searched:?}");
}

/// Tiles a search opens on its way: the least budget that finds it.
fn search_work(map: &MapChunkGenerator, from: TileCoord, to: TileCoord) -> u32 {
    let (mut low, mut high) = (0, 40_000);
    while low + 1 < high {
        let budget = (low + high) / 2;
        match find_path(map, from, to, budget) {
            MovementOutcome::Path(_) => high = budget,
            _ => low = budget,
        }
    }
    high
}

#[test]
fn mountains_take_no_town_site_and_no_province() {
    let atlas =
        |map: &MapChunkGenerator| crate::ProvinceAtlas::generate(map, 1, &|| false).unwrap();
    // Four by four open tiles where a Governor looks for them.
    let site = |map: &MapChunkGenerator, seat: TileCoord| {
        let open = |x: i32, y: i32| {
            (0..16).all(|i| {
                let at = TileCoord::new(x + i % 4, y + i / 4);
                map.tile_at(at).is_some_and(|tile| tile.passable)
            })
        };
        [0, 4, 8, 12]
            .iter()
            .any(|d| (-1..=1).any(|dy| (-1..=1).any(|dx| open(seat.x + dx * d, seat.y + dy * d))))
    };
    let region = high_country().with_latitude(0, 0);
    let world = high_country().with_world_latitudes();
    let (before, after) = (atlas(&region), atlas(&world));
    assert_eq!(before.provinces.len(), after.provinces.len());
    for (old, new) in before.provinces.iter().zip(&after.provinces) {
        assert!(site(&world, new.seat), "no town fits at {:?}", new.seat);
        assert!(
            !site(&region, old.seat) || site(&world, old.seat),
            "the town site at {:?} is lost",
            old.seat
        );
    }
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
