use super::flat::{enclosed_local_terrain, flat_terrain_with_width};
use super::*;
use crate::{EnvironmentPageError, RoutePlanner, RoutePlannerPoll};

fn flat_terrain() -> MapChunkGenerator {
    flat_terrain_with_width(128)
}

#[test]
fn fixed_route_planner_resumes_the_same_frontier() {
    let terrain = flat_terrain();
    let overlay = ResourceOverlay::default();
    let mut planner = RoutePlanner::new(TileCoord::new(1, 1), TileCoord::new(20, 1), 4_096);
    let mut previous_expansions = 0;
    let mut polls = 0;
    let path = 'polls: loop {
        polls += 1;
        assert!(polls <= 8_192);
        assert!(previous_expansions <= 4_096);
        let result = planner.poll(&terrain, &overlay, 1, &|| false);
        assert!(planner.expansions() >= previous_expansions);
        previous_expansions = planner.expansions();
        match result {
            RoutePlannerPoll::Pending => continue,
            RoutePlannerPoll::Path(path) => break 'polls path,
            other => panic!("fixed flat route failed: {other:?}"),
        }
    };
    assert_eq!(path.tiles.first(), Some(&TileCoord::new(1, 1)));
    assert_eq!(path.tiles.last(), Some(&TileCoord::new(20, 1)));
    assert!(planner.is_terminal());
}

#[test]
fn equivalent_budget_partitions_reach_the_same_route_and_planner_hash() {
    let terrain = flat_terrain();
    let overlay = ResourceOverlay::default();
    let origin = TileCoord::new(1, 1);
    let destination = TileCoord::new(20, 1);
    let mut partitioned = RoutePlanner::new(origin, destination, 4_096);
    let mut partitioned_result = RoutePlannerPoll::Pending;
    for _ in 0..8_192 {
        let mut before = blake3::Hasher::new();
        partitioned.update_hash(&mut before);
        partitioned_result = partitioned.poll(&terrain, &overlay, 1, &|| false);
        let mut after = blake3::Hasher::new();
        partitioned.update_hash(&mut after);
        if matches!(partitioned_result, RoutePlannerPoll::Pending) {
            assert_ne!(before.finalize(), after.finalize());
        } else {
            break;
        }
    }
    assert!(partitioned.is_terminal());

    let mut single = RoutePlanner::new(origin, destination, 4_096);
    let single_result = single.poll(&terrain, &overlay, 8_192, &|| false);
    assert_eq!(partitioned_result, single_result);
    let mut partitioned_hash = blake3::Hasher::new();
    partitioned.update_hash(&mut partitioned_hash);
    let mut single_hash = blake3::Hasher::new();
    single.update_hash(&mut single_hash);
    assert_eq!(partitioned_hash.finalize(), single_hash.finalize());
}

#[path = "reconstruction.rs"]
mod reconstruction_tests;

#[test]
fn planner_reports_search_limit_without_becoming_a_cacheable_unreachable() {
    let terrain = flat_terrain();
    let overlay = ResourceOverlay::default();
    let mut planner = RoutePlanner::new(TileCoord::new(1, 1), TileCoord::new(20, 1), 1);
    assert_eq!(
        planner.poll(&terrain, &overlay, 1, &|| false),
        RoutePlannerPoll::Pending
    );
    assert_eq!(
        planner.poll(&terrain, &overlay, 1, &|| false),
        RoutePlannerPoll::SearchLimit
    );
    assert_ne!(
        planner.poll(&terrain, &overlay, 1, &|| false),
        RoutePlannerPoll::Unreachable
    );
}

#[test]
fn planner_budget_exhaustion_does_not_restart_a_stale_frontier() {
    let terrain = flat_terrain_with_width(512);
    let overlay = ResourceOverlay::default();
    let mut planner = RoutePlanner::new(TileCoord::new(1, 1), TileCoord::new(300, 1), 1);
    assert_eq!(
        planner.poll(&terrain, &overlay, 1, &|| false),
        RoutePlannerPoll::Pending
    );
    let mut before = blake3::Hasher::new();
    planner.update_hash(&mut before);
    assert_eq!(
        planner.poll(&terrain, &overlay, 1, &|| false),
        RoutePlannerPoll::SearchLimit
    );
    let mut after = blake3::Hasher::new();
    planner.update_hash(&mut after);
    assert_ne!(before.finalize(), after.finalize());
    assert_eq!(
        planner.poll(&terrain, &overlay, 1, &|| false),
        RoutePlannerPoll::SearchLimit
    );
}

#[test]
fn cancellation_is_a_typed_environment_failure() {
    let terrain = flat_terrain();
    let overlay = ResourceOverlay::default();
    let mut planner = RoutePlanner::new(TileCoord::new(1, 1), TileCoord::new(20, 1), 4_096);
    assert_eq!(
        planner.poll(&terrain, &overlay, 1, &|| true),
        RoutePlannerPoll::Environment(EnvironmentPageError::Cancelled)
    );
}

#[test]
fn zero_budget_poll_honors_cancellation_after_initialization() {
    let terrain = flat_terrain();
    let overlay = ResourceOverlay::default();
    let mut planner = RoutePlanner::new(TileCoord::new(1, 1), TileCoord::new(20, 1), 4_096);
    assert_eq!(
        planner.poll(&terrain, &overlay, 0, &|| false),
        RoutePlannerPoll::Pending
    );
    assert_eq!(
        planner.poll(&terrain, &overlay, 0, &|| true),
        RoutePlannerPoll::Environment(EnvironmentPageError::Cancelled)
    );
}

#[test]
fn exhausted_direct_search_becomes_unreachable_once() {
    let terrain = enclosed_local_terrain();
    let overlay = ResourceOverlay::default();
    let mut planner = RoutePlanner::new(TileCoord::new(0, 0), TileCoord::new(1, 1), 4_096);
    assert_eq!(
        planner.poll(&terrain, &overlay, 64, &|| false),
        RoutePlannerPoll::Unreachable
    );
    assert!(planner.is_terminal());
    assert_eq!(
        planner.poll(&terrain, &overlay, 64, &|| false),
        RoutePlannerPoll::Unreachable
    );
}

#[test]
fn identical_origin_and_destination_emit_one_tile_path() {
    let terrain = flat_terrain();
    let overlay = ResourceOverlay::default();
    let origin = TileCoord::new(1, 1);
    let mut planner = RoutePlanner::new(origin, origin, 16);
    assert_eq!(
        planner.poll(&terrain, &overlay, 16, &|| false),
        RoutePlannerPoll::Path(Path {
            tiles: vec![origin],
            cost: 0,
        })
    );
    assert!(planner.is_terminal());
    assert_eq!(
        planner.poll(&terrain, &overlay, 0, &|| false),
        RoutePlannerPoll::Complete
    );
}

#[path = "pocket_budget.rs"]
mod pocket_budget;
