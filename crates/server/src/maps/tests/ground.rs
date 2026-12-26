//! The squares of fine ground say exactly what the prepared map holds.
use super::super::{
    ground::{LAND_LEVELS, LAND_STRIDE, MAX_LEVEL, OUTSIDE, SIDE, STRIDE, land, square, swayed},
    minimap::{MinimapClass, classify},
};
use aoe_core::TileCoord;
use aoe_map::{MapChunkGenerator, NavigationSnapshot, ResourceKind, WaterKind};
use std::sync::Arc;

const TILES: i32 = 150;

fn prepared() -> (MapChunkGenerator, NavigationSnapshot) {
    let terrain = MapChunkGenerator::new([7; 32], 11, TILES);
    let side = 5;
    let (mut bytes, mut records) = (Vec::new(), Vec::new());
    for y in 0..side {
        for x in 0..side {
            let chunk = terrain
                .prepare_static_navigation_chunk(x, y, &|| false)
                .expect("chunk");
            let start = bytes.len();
            bytes.extend(chunk.encode().expect("bytes"));
            records.push(start..bytes.len());
        }
    }
    let snapshot = NavigationSnapshot::from_storage(side, Arc::new(bytes), records, &|| false)
        .expect("snapshot");
    (terrain, snapshot)
}

#[test]
fn every_tree_and_water_tile_shows_and_coarser_squares_count_the_same() {
    let (terrain, snapshot) = prepared();
    let fine = square(&snapshot, 0, (0, 0), &|| false).expect("fine square");
    assert_eq!(fine.len(), 3 * STRIDE * STRIDE);
    let (mut trees, mut wet) = (0, 0);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let tile = TileCoord::new(x as i32, y as i32);
            let (ground, node) = terrain
                .tile_and_node_with_cancel(tile, &|| false)
                .expect("tile")
                .expect("inside");
            let at = (y + 1) * STRIDE + x + 1;
            let water = fine[STRIDE * STRIDE + at];
            assert_eq!(water & 63 > 0, ground.water != WaterKind::None, "{tile:?}");
            let tree = ground.water == WaterKind::None
                && node.is_some_and(|node| node.kind == ResourceKind::Wood);
            assert_eq!(fine[at], if tree { OUTSIDE - 1 } else { 0 }, "{tile:?}");
            trees += usize::from(tree);
            wet += usize::from(water > 0);
        }
    }
    assert!(trees > 0 && wet > 0, "the test map needs forest and water");
    // Level 1, sample (3, 5) covers tiles 6..8 x 10..12.
    let coarse = square(&snapshot, 1, (0, 0), &|| false).expect("coarse square");
    for y in 0..32 {
        for x in 0..32 {
            let sum: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .map(|(dx, dy)| fine[(2 * y + dy + 1) * STRIDE + 2 * x + dx + 1])
                .map(u32::from)
                .iter()
                .sum();
            assert_eq!(
                u32::from(coarse[(y + 1) * STRIDE + x + 1]),
                sum.div_ceil(4),
                "{x},{y}"
            );
        }
    }
}

#[test]
fn squares_meet_at_their_borders_and_end_with_the_map() {
    let (_, snapshot) = prepared();
    let left = square(&snapshot, 0, (0, 0), &|| false).expect("left");
    let right = square(&snapshot, 0, (1, 0), &|| false).expect("right");
    for y in 1..STRIDE - 1 {
        assert_eq!(left[y * STRIDE + SIDE + 1], right[y * STRIDE + 1]);
        assert_eq!(left[y * STRIDE + SIDE], right[y * STRIDE]);
        assert_eq!(left[y * STRIDE], OUTSIDE);
        let beyond = TILES as usize - SIDE + 1;
        assert_ne!(right[y * STRIDE + beyond - 1], OUTSIDE);
        assert_eq!(right[y * STRIDE + beyond], OUTSIDE);
    }
    assert!(square(&snapshot, 0, (2, 0), &|| false).is_none());
    assert!(square(&snapshot, MAX_LEVEL, (0, 0), &|| false).is_some());
    assert!(square(&snapshot, 0, (0, 0), &|| true).is_none());
}

#[test]
fn open_land_is_told_in_the_classes_of_the_raster_and_meets_at_the_borders() {
    let (terrain, _) = prepared();
    let class = |x: i32, y: i32| {
        terrain
            .raster_surface_with_cancel(TileCoord::new(x, y), &|| false)
            .expect("surface")
            .map(classify)
    };
    let covered = |class| {
        matches!(
            class,
            MinimapClass::Forest
                | MinimapClass::Shore
                | MinimapClass::River
                | MinimapClass::Lake
                | MinimapClass::Ocean
        )
    };
    let mut kinds = std::collections::BTreeSet::new();
    for level in 0..=LAND_LEVELS {
        let told = land(&terrain, level, (0, 0), 60_000, &|| false).expect("land");
        assert_eq!(told.len(), LAND_STRIDE * LAND_STRIDE);
        for y in 1..LAND_STRIDE {
            for x in 1..LAND_STRIDE {
                // The first tile of the pair's second sample is its centre.
                let tile = |at: usize| ((2 * at - 1) << level) as i32;
                let at = TileCoord::new(tile(x), tile(y));
                let inside = at.x < TILES && at.y < TILES;
                let shown = if inside { swayed(at) } else { at };
                assert!((shown.x - tile(x)).abs().max((shown.y - tile(y)).abs()) <= 3);
                let wanted = match class(shown.x, shown.y) {
                    Some(class) if !covered(class) => class as u8 + 1,
                    _ => 0,
                };
                let got = told[y * LAND_STRIDE + x];
                assert_eq!(got, wanted, "level {level}, {x},{y}");
                kinds.insert(got);
            }
        }
        assert!(told[..LAND_STRIDE].iter().all(|&kind| kind == 0), "beyond");
    }
    assert!(kinds.contains(&0) && kinds.len() > 2, "{kinds:?}");
    let left = land(&terrain, 0, (0, 0), 60_000, &|| false).expect("left");
    let right = land(&terrain, 0, (1, 0), 60_000, &|| false).expect("right");
    for row in 0..LAND_STRIDE {
        let at = |x: usize| row * LAND_STRIDE + x;
        assert_eq!(left[at(LAND_STRIDE - 2)], right[at(0)]);
        assert_eq!(left[at(LAND_STRIDE - 1)], right[at(1)]);
    }
    assert!(land(&terrain, 0, (0, 0), 60_000, &|| true).is_none());
}
