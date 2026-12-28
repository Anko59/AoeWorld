use super::*;

fn city_row(id: u32, name: &str, latitude: f64, longitude: f64, population: u64) -> String {
    format!(
        "{id}\t{name}\t{name}\t\t{latitude}\t{longitude}\tP\tPPL\tFR\t\t\t\t\t\t{population}\t\t0\tEurope/Paris\t2026-01-01\n"
    )
}

fn nearest(atlas: &[City], at: [f64; 3]) -> Option<&str> {
    preferred_city(atlas, at, |_| true)
}

#[test]
fn a_populous_nearby_city_has_priority_over_a_closer_small_town() {
    let rows = [
        city_row(1, "Small Town", 48.55, 2.0, 20_000),
        city_row(2, "Metropolis", 49.0, 2.0, 2_000_000),
        city_row(3, "Distant Capital", 55.0, 2.0, 10_000_000),
    ]
    .concat();
    let atlas = read(rows.as_bytes()).unwrap();
    let at = direction(48.5_f64.to_radians(), 2_f64.to_radians());
    assert_eq!(nearest(&atlas, at), Some("Metropolis"));
}

#[test]
fn colocated_seats_get_different_real_city_names() {
    let rows = [
        city_row(1, "Metropolis", 48.55, 2.0, 2_000_000),
        city_row(2, "Metropolis", 48.6, 2.0, 1_000_000),
        city_row(3, "Riverside", 49.0, 2.0, 250_000),
    ]
    .concat();
    let atlas = read(rows.as_bytes()).unwrap();
    let at = direction(48.5_f64.to_radians(), 2_f64.to_radians());
    let starts = [(PlayerId(0), at), (PlayerId(1), at)].into();
    let names = assign_cities(
        &atlas,
        starts,
        [(PlayerId(0), false), (PlayerId(1), false)].into(),
        fallback_name,
    );
    assert_eq!(names[&PlayerId(0)], "Metropolis");
    assert_eq!(names[&PlayerId(1)], "Riverside");
    let mixed = assign_cities(
        &atlas,
        [(PlayerId(0), at), (PlayerId(1), at)].into(),
        [(PlayerId(0), true), (PlayerId(1), false)].into(),
        fallback_name,
    );
    assert_eq!(mixed[&PlayerId(0)], "Riverside");
    assert_eq!(mixed[&PlayerId(1)], "Metropolis");
}

#[test]
fn names_follow_real_start_coordinates_and_keep_local_spelling() {
    let rows = [
        city_row(3, "Île du Nord", 49.0, 2.0, 25_000),
        city_row(5, "Sud", 48.0, 2.0, 25_000),
        city_row(2, "Hill", 48.4, 2.0, 500_000).replace("\tP\tPPL\t", "\tT\tHLL\t"),
    ]
    .concat();
    let atlas = read(rows.as_bytes()).unwrap();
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
    let rows = [
        city_row(1, "East", 0.0, 90.0, 25_000),
        city_row(2, "Midway", 0.0, 45.0, 25_000),
        city_row(3, "North", 45.0, 90.0, 25_000),
        city_row(4, "South", -45.0, 90.0, 25_000),
    ]
    .concat();
    let atlas = read(rows.as_bytes()).unwrap();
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
        nearest(
            &atlas,
            map.location(side * 0.75, side / MapRequest::WORLD_SINE_SPAN)
        ),
        Some("East")
    );
    assert_eq!(
        nearest(
            &atlas,
            map.location(
                side * 0.75,
                side * (1.0 - 45_f64.to_radians().sin()) / MapRequest::WORLD_SINE_SPAN
            )
        ),
        Some("North")
    );
    assert_eq!(
        nearest(
            &atlas,
            map.location(
                side * 0.75,
                side * (1.0 + 45_f64.to_radians().sin()) / MapRequest::WORLD_SINE_SPAN
            )
        ),
        Some("South")
    );
}

#[test]
fn equal_distance_prefers_the_stable_geonames_id() {
    let rows = [
        city_row(9, "Later", 48.5, 2.0, 25_000),
        city_row(3, "Earlier", 48.5, 2.0, 25_000),
    ]
    .concat();
    let atlas = read(rows.as_bytes()).unwrap();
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

#[test]
fn offline_realms_are_distinct_and_repeat_only_for_the_same_map_and_seed() {
    let dir = tempfile::tempdir().unwrap();
    let names = |map_seed, seed| {
        let request = MapRequest {
            seed: map_seed,
            ..MapRequest::default()
        };
        let package =
            aoe_map::MapPackage::new(aoe_map::MAP_GENERATOR_VERSION, request, vec![]).unwrap();
        let places = Places::new(&package, None, seed, dir.path());
        let seats = (0..1000).map(|id| (PlayerId(id), false)).collect();
        places.assign(BTreeMap::new(), seats)
    };
    let first = names(1, 2);
    assert_eq!(first, names(1, 2));
    assert_ne!(first[&PlayerId(0)], names(1, 3)[&PlayerId(0)]);
    assert_ne!(first[&PlayerId(0)], names(2, 2)[&PlayerId(0)]);
    assert_eq!(first.values().collect::<BTreeSet<_>>().len(), 1000);
    assert_eq!(unique_names(first.keys().copied(), first.clone()), first);
}

#[test]
fn the_cut_uses_source_tiles_and_keeps_sparse_player_ids() {
    use aoe_core::TileRect;
    let dir = tempfile::tempdir().unwrap();
    let request = MapRequest {
        center_latitude_e7: 0,
        center_longitude_e7: 0,
        requested_side_meters: 960_000,
        compression: aoe_map::Ratio::new(240, 1).unwrap(),
        ..MapRequest::default()
    };
    let package =
        aoe_map::MapPackage::new(aoe_map::MAP_GENERATOR_VERSION, request, vec![]).unwrap();
    let cut = TileRect::from_xywh(900, 900, 200, 200);
    let place = Places::new(&package, Some(cut), 4, dir.path());
    let local = TileRect::from_xywh(98, 98, 4, 4);
    let rows = [
        city_row(1, "Centre", 0.0, 0.0, 50_000),
        city_row(2, "Corner", 3.9, -3.9, 500_000),
    ]
    .concat();
    std::fs::write(dir.path().join(GAZETTEER), rows).unwrap();
    let at = centre(&place.map, place.origin, local);
    let player = PlayerId(75);
    let names = place.assign([(player, at)].into(), [(player, false)].into());
    assert_eq!(names[&player], "Centre");
    assert!(invented([Some("Alderford"), None].into_iter()));
    assert!(!invented(names.values().map(|name| Some(name.as_str()))));
}
