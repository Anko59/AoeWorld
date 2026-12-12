//! Lazy work must obey the same per-poll budget as exact tile searches.
use super::super::*;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
use crate::{MAX_ROUTE_PLANNER_WORK, RoutePlanner, RoutePlannerPoll};

#[test]
fn a_prepared_far_order_starts_before_exploring_its_land_mass() {
    let generator = flat_terrain_with_water_wall(16_000, 32, -1);
    let overlay = ResourceOverlay::default();
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let mut planner = RoutePlanner::new(
        TileCoord::new(100, 100),
        TileCoord::new(15_800, 100),
        MAX_ROUTE_PLANNER_WORK,
    );
    let first = planner.poll(&generator, &overlay, 16_384, &|| {
        generator.walk_cache_usage().1 > 64
    });
    assert!(matches!(first, RoutePlannerPoll::Path(_)), "{first:?}");
    assert!(generator.walk_cache_usage().1 <= 64);
    for _ in 0..200 {
        let before = generator.walk_cache_usage().1;
        planner.plan_ahead(&generator, &overlay, 1_024, &|| false);
        assert!(
            generator.walk_cache_usage().1 <= before + 12,
            "one small lookahead composed a region"
        );
    }
}

#[test]
fn exhausted_endpoint_budget_does_not_prepare_a_portal_chunk() {
    let generator = flat_terrain_with_water_wall(512, -1, -1);
    let mut search = incremental::Search::new(TileCoord::new(1, 20), TileCoord::new(500, 20), 256);
    let mut remaining = (32 * 32 * 9 + 32 * 8) * 2;
    assert_eq!(
        search
            .poll_overlay(
                &generator,
                &crate::ResourceOverlay::default(),
                &mut remaining,
                None,
                &|| false
            )
            .unwrap(),
        None
    );
    assert_eq!(remaining, 0);
    assert!(generator.portal_cache().lock().unwrap().chunks.is_empty());
}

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

#[test]
fn four_chunk_island_is_rejected_without_walking_the_continent() {
    let generator = flat_terrain_with_water_wall(4096, -1, -1);
    let mut overlay = ResourceOverlay::default();
    for (x, y, width, height) in [
        (480, 480, 65, 1),
        (480, 544, 65, 1),
        (480, 481, 1, 63),
        (544, 481, 1, 63),
    ] {
        overlay
            .add_footprint(aoe_core::TileRect::from_xywh(x, y, width, height))
            .unwrap();
    }
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let origin = TileCoord::new(470, 512);
    let target = TileCoord::new(512, 512);
    let run = |slice| {
        let mut proof = generator
            .navigation_resolution(&overlay, origin, target, &|| false)
            .unwrap()
            .unwrap();
        let mut work = 0;
        loop {
            let mut remaining = slice;
            let result = proof
                .poll(&generator, &mut remaining, None, &|| false)
                .unwrap();
            work += slice - remaining;
            assert!(work < 65_536, "exhausted the local search budget");
            if let Some(result) = result {
                let mut hash = blake3::Hasher::new();
                proof.update_hash(&mut hash);
                break (work, result, hash.finalize());
            }
        }
    };
    let cold = run(16_384);
    assert_eq!(
        cold.1,
        ResolutionOutcome::Destination(Some(TileCoord::new(512, 479)))
    );
    assert_eq!(cold, run(73));
    assert_eq!(cold, run(1));
}

#[test]
fn a_closed_river_requires_exploring_only_the_origins_continent() {
    let generator = flat_terrain_with_water_wall(2048, -1, -1);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(1024, 0, 1, 2048))
        .unwrap();
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let run = |slice| {
        let mut proof = generator
            .navigation_resolution(
                &overlay,
                TileCoord::new(100, 1000),
                TileCoord::new(1900, 1000),
                &|| false,
            )
            .unwrap()
            .unwrap();
        let mut work = 0;
        loop {
            let mut remaining = slice;
            let result = proof
                .poll(
                    &generator,
                    &mut remaining,
                    Some((3 * 1024 * 1024, crate::MAX_ROUTE_PLANNER_NODES)),
                    &|| false,
                )
                .unwrap();
            work += slice - remaining;
            if let Some(result) = result {
                break (work, result);
            }
        }
    };
    let cold = run(65_536);
    assert_eq!(
        cold.1,
        ResolutionOutcome::Destination(Some(TileCoord::new(1023, 1000)))
    );
    assert_eq!(cold, run(971));
}

#[test]
fn zero_total_component_work_ends_without_preparing_a_chunk() {
    let generator = flat_terrain_with_water_wall(128, -1, -1);
    let overlay = ResourceOverlay::default();
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let mut resolution = generator
        .navigation_resolution(
            &overlay,
            TileCoord::new(10, 10),
            TileCoord::new(20, 10),
            &|| false,
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        resolution.poll(&generator, &mut 1, Some((0, 64)), &|| false),
        Ok(Some(ResolutionOutcome::Bounded))
    );
    assert_eq!(generator.walk_cache_usage().1, 0);
}
