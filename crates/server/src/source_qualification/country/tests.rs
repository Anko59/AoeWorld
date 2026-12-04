use super::diagnostics::{nearest_source, straight_destinations};
use super::*;

#[test]
fn bounded_start_outcomes_remain_distinct_and_unqualified() {
    for (outcome, label) in [
        (StartSearchResult::Unavailable, "unavailable"),
        (StartSearchResult::LimitReached, "limit_reached"),
        (StartSearchResult::Cancelled, "cancelled"),
    ] {
        assert_eq!(start_result(outcome), (label, None));
    }
    assert_eq!(
        start_result(StartSearchResult::Found(TileCoord::new(12, 34))),
        ("found", Some([12, 34]))
    );
    let report = SourceCountryProbe {
        policy: "test-only",
        content_hash: "test-only".into(),
        source_lock_count: 0,
        indexed_pages: 0,
        tiles_per_side: 20_000,
        typed_hydrology: false,
        hydrology_index: None,
        ordinary_start: "limit_reached",
        start: None,
        start_neighbourhood: Vec::new(),
        local_component: None,
        native_local_orders: Vec::new(),
        routes: Vec::new(),
        far_routes: Vec::new(),
        live_activation: false,
        hardware_qualified: false,
    };
    let value = serde_json::to_value(report).expect("diagnostic report");
    assert_eq!(value["live_activation"], false);
    assert_eq!(value["hardware_qualified"], false);
    assert!(value["start"].is_null());
    assert_eq!(value["routes"], serde_json::json!([]));
    assert_eq!(value["start_neighbourhood"], serde_json::json!([]));
}

#[test]
fn procedural_package_cannot_be_country_source_evidence() {
    let request = aoe_map::MapRequest {
        requested_side_meters: 1_200_000,
        compression: aoe_map::Ratio::new(30, 1).expect("compression"),
        ..aoe_map::MapRequest::default()
    };
    let package = MapPackage::new(aoe_map::GENERATION_RECIPE_VERSION, request, Vec::new())
        .expect("procedural package");
    assert!(!supported_country(&package));
}

#[test]
fn synthetic_fixed_cardinal_samples_are_bounded_not_real_source_evidence() {
    let origin = TileCoord::new(9999, 9999);
    let mut count = 0;
    for (direction, endpoint) in
        DIRECTIONS
            .into_iter()
            .zip([[10127, 9999], [9999, 10127], [9871, 9999], [9999, 9871]])
    {
        let samples: Vec<_> = straight_destinations(origin, direction).collect();
        assert_eq!(samples.len(), 128);
        let mut previous = origin;
        for (step, tile) in &samples {
            assert!((1..=128).contains(step));
            assert_eq!(previous.x.abs_diff(tile.x) + previous.y.abs_diff(tile.y), 1);
            previous = *tile;
        }
        assert_eq!([previous.x, previous.y], endpoint);
        count += samples.len();
    }
    assert_eq!(count, 512);
    assert_eq!(nearest_source(origin, 128, 20_000), [63, 63]);
    assert_eq!(
        nearest_source(TileCoord::new(19_999, 0), 1024, 20_000),
        [1023, 0]
    );
    assert_eq!(
        nearest_source(TileCoord::new(10_000, 10_000), 128, 20_000),
        [64, 64]
    );
}

#[test]
fn synthetic_rejected_local_order_does_not_become_an_arrival() {
    let config =
        aoe_core::WorldConfig::new(64, 64, aoe_core::Seed(1)).expect("synthetic movement config");
    let world = aoe_simulation::GameWorld::new(config).expect("synthetic uniform world");
    // issue_move canonicalizes positions; an out-of-range target is clamped,
    // so exercise an origin error instead of fabricating an invalid verdict.
    assert!(
        movement::advance_order(
            world,
            TileCoord::new(-1, -1),
            TileCoord::new(32, 0),
            movement::OrderCase::Nearby32,
        )
        .is_err()
    );
}
