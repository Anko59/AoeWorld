use super::components::forest_pattern;
use super::*;
use aoe_core::Seed;
#[test]
fn boundary_tree_objects_are_grouped_as_eight_connected_forest_clumps() {
    let blocker_cells = BTreeMap::from([
        (TileCoord::new(1, 1), "tree_object"),
        (TileCoord::new(2, 1), "tree_object"),
        (TileCoord::new(2, 2), "tree_object"),
        (TileCoord::new(10, 10), "tree_object"),
    ]);
    let evidence = forest_pattern(&blocker_cells);
    assert_eq!(evidence.tree_blocker_tiles, 4);
    assert_eq!(evidence.eight_connected_clumps, 2);
    assert_eq!(evidence.largest_clump_tiles, 3);
    assert_eq!(evidence.isolated_tree_tiles, 1);
}

#[test]
fn bounded_connectivity_probe_distinguishes_proven_and_exhausted_components() {
    let config = WorldConfig::new(8, 8, Seed(1)).expect("config");
    let terrain = Terrain::uniform(1);
    let connected = bounded_connectivity_diagnostic(
        &terrain,
        config,
        TileCoord::new(3, 1),
        TileCoord::new(3, 5),
    )
    .expect("connected probe");
    assert_eq!(
        connected.outcome,
        super::super::navigation_report::ConnectivityProbeOutcome::Connected
    );
    assert_eq!(connected.connected_parallel_corridor_x_offset, Some(0));
    assert!(connected.visited_tiles < connected.node_limit);

    let disconnected = bounded_connectivity_diagnostic(
        &terrain,
        config,
        TileCoord::new(3, 1),
        TileCoord::new(10, 1),
    )
    .expect("exhausted probe");
    assert_eq!(
        disconnected.outcome,
        super::super::navigation_report::ConnectivityProbeOutcome::Disconnected
    );
    assert_eq!(disconnected.frontier_tiles_at_stop, 0);
}

#[test]
fn source_coordinates_round_trip_and_reject_impossible_axes() {
    assert_eq!(
        nearest_source_coordinate(TileCoord::new(31, 31), 64, 64).expect("source coordinate"),
        (31, 31)
    );
    assert_eq!(
        nearest_source_coordinate(TileCoord::new(-1, 64), 64, 64).expect("clamped coordinate"),
        (0, 63)
    );
    assert!(matches!(
        nearest_source_coordinate(TileCoord::new(0, 0), 0, 64),
        Err(EnvironmentPageError::Invalid)
    ));
    assert!(matches!(
        nearest_source_coordinate(TileCoord::new(0, 0), 64, 0),
        Err(EnvironmentPageError::Invalid)
    ));
}
