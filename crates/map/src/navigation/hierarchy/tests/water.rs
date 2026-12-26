use super::super::*;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
use std::collections::BTreeMap;

/// Water bodies from a full-map flood of the generator's own water, the
/// oracle the snapshot's chunk-joined bodies must match.
fn flooded(generator: &MapChunkGenerator) -> BTreeMap<(i32, i32), u32> {
    let width = generator.width_tiles();
    let wet = |x: i32, y: i32| {
        generator
            .water_at_with_cancel(TileCoord::new(x, y), &|| false)
            .unwrap()
            .is_some_and(|kind| kind != crate::WaterKind::None)
    };
    let mut bodies = BTreeMap::new();
    let mut next = 0;
    for y in 0..width {
        for x in 0..width {
            if !wet(x, y) || bodies.contains_key(&(x, y)) {
                continue;
            }
            let mut stack = vec![(x, y)];
            bodies.insert((x, y), next);
            while let Some((x, y)) = stack.pop() {
                for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    if nx >= 0
                        && ny >= 0
                        && nx < width
                        && ny < width
                        && wet(nx, ny)
                        && !bodies.contains_key(&(nx, ny))
                    {
                        bodies.insert((nx, ny), next);
                        stack.push((nx, ny));
                    }
                }
            }
            next += 1;
        }
    }
    bodies
}

pub(super) fn prepared(make: impl Fn() -> MapChunkGenerator, packed: bool) -> MapChunkGenerator {
    let source = make();
    let side = source.navigation_chunk_side();
    let chunks: Vec<_> = (0..side)
        .flat_map(|y| (0..side).map(move |x| (x, y)))
        .map(|(x, y)| {
            source
                .prepare_static_navigation_chunk(x, y, &|| false)
                .unwrap()
        })
        .collect();
    let terrain = make();
    if packed {
        let mut bytes = Vec::new();
        let records = chunks
            .iter()
            .map(|chunk| {
                let start = bytes.len();
                bytes.extend(chunk.encode().unwrap());
                start..bytes.len()
            })
            .collect();
        let snapshot =
            NavigationSnapshot::from_storage(side, Arc::new(bytes), records, &|| false).unwrap();
        terrain
            .install_navigation_snapshot(Arc::new(snapshot))
            .unwrap();
    } else {
        terrain.install_static_navigation(chunks).unwrap();
    }
    terrain
}

fn check(make: impl Fn() -> MapChunkGenerator) -> usize {
    let oracle = make();
    let flood = flooded(&oracle);
    for packed in [false, true] {
        let terrain = prepared(&make, packed);
        let before = terrain.terrain_compositions();
        let width = terrain.width_tiles();
        let mut pairs = BTreeMap::new();
        for y in 0..width {
            for x in 0..width {
                let tile = TileCoord::new(x, y);
                assert_eq!(
                    terrain.water_at_with_cancel(tile, &|| false).unwrap(),
                    oracle.water_at_with_cancel(tile, &|| false).unwrap(),
                    "water kind at {tile:?}"
                );
                let body = terrain.static_water_body(tile).unwrap();
                assert_eq!(body.is_some(), flood.contains_key(&(x, y)), "{tile:?}");
                if let (Some(body), Some(&label)) = (body, flood.get(&(x, y))) {
                    // One body per flooded sea, and one sea per body.
                    assert_eq!(*pairs.entry(body).or_insert(label), label, "{tile:?}");
                }
            }
        }
        let seas: std::collections::BTreeSet<_> = pairs.values().collect();
        assert_eq!(seas.len(), pairs.len());
        assert_eq!(
            terrain.terrain_compositions(),
            before,
            "a prepared package answers water without composing"
        );
        assert_eq!(terrain.static_water_body(TileCoord::new(-1, 0)), Some(None));
    }
    flood
        .values()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

#[test]
fn static_water_bodies_match_a_full_flood_across_chunk_borders() {
    // One strait crossing the horizontal chunk border, cut nowhere.
    assert_eq!(check(|| flat_terrain_with_water_wall(64, 32, -1)), 1);
    // Procedural lakes and seas over nine chunks.
    check(|| MapChunkGenerator::new([7; 32], 11, 96));
}

#[test]
fn a_generator_without_a_snapshot_has_no_static_water() {
    let terrain = flat_terrain_with_water_wall(64, 32, -1);
    assert_eq!(terrain.static_water_body(TileCoord::new(32, 3)), None);
    assert!(terrain.terrain_compositions() == 0);
    terrain
        .water_at_with_cancel(TileCoord::new(32, 3), &|| false)
        .unwrap();
    assert!(terrain.terrain_compositions() > 0);
}

#[test]
fn public_terrain_follows_walk_and_water_runs_without_warming_the_point_cache() {
    let make = || flat_terrain_with_water_wall(64, 32, 5);
    let oracle = make();
    for packed in [false, true] {
        let snapshot = prepared(make, packed).navigation_snapshot().unwrap();
        let before = snapshot.heap_bytes();
        for key in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let mut cells = snapshot.terrain_chunk(key).unwrap();
            for index in 0..grid::CELLS {
                let tile = grid::tile(key, index);
                let walk = oracle
                    .walk_at_with_cancel(tile, &|| false)
                    .unwrap()
                    .unwrap();
                let water = oracle
                    .water_at_with_cancel(tile, &|| false)
                    .unwrap()
                    .unwrap();
                assert_eq!(cells.next(), Some(Some((walk, water))), "{tile:?}");
            }
            assert_eq!(cells.next(), None);
        }
        assert!(snapshot.terrain_chunk((-1, 0)).is_none());
        assert_eq!(snapshot.heap_bytes(), before);
    }
}
