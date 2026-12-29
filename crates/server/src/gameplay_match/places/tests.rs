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
