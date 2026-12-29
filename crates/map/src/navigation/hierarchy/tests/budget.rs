//! Lazy work must obey the same per-poll budget as exact tile searches.
use super::super::*;
use crate::MAX_ROUTE_PLANNER_WORK;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;

#[test]
fn component_refinement_is_independent_of_slices_and_cached_answers() {
    let generator = flat_terrain_with_water_wall(64, 32, -1);
    let overlay = ResourceOverlay::default();
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let origin = TileCoord::new(1, 20);
    let destination = TileCoord::new(62, 20);
    let run = |slice| {
        let mut resolution = generator
            .navigation_resolution(&overlay, origin, destination, &|| false)
            .unwrap()
            .unwrap();
        let mut work = 0;
        loop {
            let mut remaining = slice;
            let outcome = resolution
                .poll(
                    &generator,
                    &mut remaining,
                    Some((MAX_ROUTE_PLANNER_WORK, crate::MAX_ROUTE_PLANNER_NODES)),
                    &|| false,
                )
                .unwrap();
            work += slice - remaining;
            if let Some(outcome) = outcome {
                let mut hash = blake3::Hasher::new();
                resolution.update_hash(&mut hash);
                return (outcome, work, hash.finalize());
            }
        }
    };
    let cold = run(16_384);
    assert_eq!(
        cold.0,
        ResolutionOutcome::Destination(Some(TileCoord::new(31, 20)))
    );
    assert_eq!(cold, run(1));
    assert_eq!(cold, run(73));
}

#[test]
fn endpoint_search_matches_exhaustive_distance_and_coordinate_order() {
    let generator = flat_terrain_with_water_wall(64, 32, -1);
    let mut overlay = ResourceOverlay::default();
    for (x, y, width, height) in [(25, 28, 7, 7), (0, 0, 3, 5), (11, 34, 3, 3)] {
        overlay
            .add_footprint(aoe_core::TileRect::from_xywh(x, y, width, height))
            .unwrap();
    }
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let origin = TileCoord::new(8, 8);
    let exclude = TileCoord::new(31, 27);
    for x in [0, 12, 31, 32, 48, 63] {
        for y in [0, 27, 31, 32, 35, 63] {
            let target = TileCoord::new(x, y);
            let expected = (0..64)
                .flat_map(|row| (0..32).map(move |col| TileCoord::new(col, row)))
                .filter(|&tile| tile != exclude && !overlay.blocks_tile(tile))
                .min_by_key(|t| ((t.x - x).pow(2) + (t.y - y).pow(2), t.y, t.x));
            let mut proof = generator
                .navigation_resolution(&overlay, origin, target, &|| false)
                .unwrap()
                .unwrap();
            proof.exclude_sealed([exclude].into());
            assert_eq!(
                proof.poll(&generator, &mut 65_536, None, &|| false),
                Ok(Some(ResolutionOutcome::Destination(expected))),
                "{target:?}"
            );
        }
    }
}
