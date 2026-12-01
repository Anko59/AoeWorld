use super::*;

#[test]
fn names_follow_real_start_coordinates_and_keep_local_spelling() {
    let atlas = read(
        "3\tÎle du Nord\tIle du Nord\t\t49.0\t2.0\tP\tPPL\n\
         5\tSud\tSud\t\t48.0\t2.0\tP\tPPL\n\
         2\tHill\tHill\t\t48.4\t2.0\tT\tHLL\n"
            .as_bytes(),
    )
    .unwrap();
    let request = MapRequest {
        center_latitude_e7: 485_000_000,
        center_longitude_e7: 20_000_000,
        ..MapRequest::default()
    };
    let map = MapCoordinates {
        request,
        side_meters: 130_000.0,
        side_tiles: 1000.0,
    };
    assert_eq!(
        nearest(&atlas, map.location(500.0, 110.0)),
        Some("Île du Nord")
    );
    assert_eq!(nearest(&atlas, map.location(500.0, 890.0)), Some("Sud"));
}

#[test]
fn whole_world_seats_use_global_longitude_and_latitude() {
    let atlas = read(
        "1\tEast\tEast\t\t0\t90\tP\tPPL\n\
         2\tMidway\tMidway\t\t0\t45\tP\tPPL\n\
         3\tNorth\tNorth\t\t45\t90\tP\tPPL\n\
         4\tSouth\tSouth\t\t-45\t90\tP\tPPL\n"
            .as_bytes(),
    )
    .unwrap();
    let request = MapRequest {
        center_latitude_e7: 0,
        center_longitude_e7: 0,
        requested_side_meters: aoe_map::WHOLE_WORLD_SIDE_METERS,
        compression: aoe_map::Ratio::new(240, 1).unwrap(),
        ..MapRequest::default()
    };
    let estimate = request.estimate().unwrap();
    let side = estimate.tiles_per_side as f64;
    let map = MapCoordinates {
        request,
        side_meters: estimate.effective_side_meters as f64,
        side_tiles: side,
    };
    assert_eq!(
        nearest(&atlas, map.location(side * 0.75, side * 0.50)),
        Some("East")
    );
    assert_eq!(
        nearest(&atlas, map.location(side * 0.75, side * 0.25)),
        Some("North")
    );
    assert_eq!(
        nearest(&atlas, map.location(side * 0.75, side * 0.75)),
        Some("South")
    );
}

#[test]
fn equal_distance_prefers_the_stable_geonames_id() {
    let atlas = read(
        "9\tLater\tLater\t\t48.5\t2.0\tP\tPPL\n\
         3\tEarlier\tEarlier\t\t48.5\t2.0\tP\tPPL\n"
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(
        nearest(&atlas, direction(48.5_f64.to_radians(), 2_f64.to_radians())),
        Some("Earlier")
    );
}

#[test]
fn fallback_realm_names_are_bounded_stable_and_distinct_for_a_thousand_seats() {
    use std::collections::BTreeSet;

    let names = (0..1000)
        .map(|id| fallback_name(PlayerId(id)))
        .collect::<BTreeSet<_>>();
    assert_eq!(names.len(), 1000);
    assert!(
        names
            .iter()
            .all(|name| aoe_protocol::valid_diplomacy_name(name))
    );
    assert_eq!(fallback_name(PlayerId(23)), fallback_name(PlayerId(23)));
}

#[test]
fn repeated_city_names_stay_distinct_even_if_the_geoname_matches_a_fallback() {
    let names = unique_names(
        [PlayerId(3), PlayerId(0), PlayerId(1), PlayerId(2)].into_iter(),
        [
            (PlayerId(0), "Lyon".to_string()),
            (PlayerId(1), "Lyon".to_string()),
            (PlayerId(2), fallback_name(PlayerId(3))),
        ]
        .into(),
    );
    assert_eq!(names[&PlayerId(0)], "Lyon");
    assert_eq!(names[&PlayerId(1)], "Lyon · Ashford");
    assert_eq!(names[&PlayerId(2)], "Briarford · Birchford");
    assert_eq!(names[&PlayerId(3)], "Briarford");
}
