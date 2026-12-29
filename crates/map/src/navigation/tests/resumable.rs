use super::flat::flat_terrain_with_width;
use super::*;
use crate::{EnvironmentPageError, RoutePlanner, RoutePlannerPoll};

fn flat_terrain() -> MapChunkGenerator {
    flat_terrain_with_width(128)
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
fn cancellation_is_a_typed_environment_failure() {
    let terrain = flat_terrain();
    let overlay = ResourceOverlay::default();
    let mut planner = RoutePlanner::new(TileCoord::new(1, 1), TileCoord::new(20, 1), 4_096);
    assert_eq!(
        planner.poll(&terrain, &overlay, 1, &|| true),
        RoutePlannerPoll::Environment(EnvironmentPageError::Cancelled)
    );
}

#[path = "pocket_budget.rs"]
mod pocket_budget;
