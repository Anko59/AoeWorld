use super::*;
use aoe_core::TileCoord;
use aoe_map::{MapRequest, ProvinceLabel};

/// Tuscany-sized map: 1000 tiles of 200 m centred on 43.5 N, 11 E.
fn request() -> MapRequest {
    MapRequest {
        center_latitude_e7: 435_000_000,
        center_longitude_e7: 110_000_000,
        requested_side_meters: 200_000,
        compression: aoe_map::Ratio::new(1, 1).unwrap(),
        ..MapRequest::default()
    }
}

fn map() -> MapCoordinates {
    MapCoordinates {
        request: request(),
        side_meters: 200_000.0,
        side_tiles: 1000.0,
    }
}

/// A gazetteer row for a city standing on the given tile.
fn city_at(id: u32, name: &str, tile: (i32, i32), population: u64, codes: &str) -> String {
    let at = map().location(f64::from(tile.0), f64::from(tile.1));
    let lat = at[2].asin().to_degrees();
    let lon = at[1].atan2(at[0]).to_degrees();
    format!(
        "{id}\t{name}\t{name}\t\t{lat}\t{lon}\tP\tPPL\t{codes}\t\t\t{population}\t\t0\tEurope/Rome\t2026-01-01\n"
    )
}

fn cities(rows: &[String]) -> Vec<City> {
    super::super::read(rows.concat().as_bytes()).unwrap()
}

fn admin1() -> Names {
    parse_names(
        "IT.16\tTuscany\tTuscany\t3165361\nIT.09\tEmilia-Romagna\tEmilia-Romagna\t3177401\n\
         IT.12\tLazio\tLazio\t3174976\n",
    )
}

fn admin2() -> Names {
    parse_names(
        "IT.16.FI\tFlorence\tFlorence\t1\nIT.16.PI\tPisa\tPisa\t2\nIT.16.SI\tSiena\tSiena\t3\n\
         IT.16.LI\tLivorno\tLivorno\t4\n",
    )
}

fn names(cities: &[City], places: &[(i32, i32, u32)]) -> Vec<Option<String>> {
    region_names(cities, &admin1(), &admin2(), &map(), places)
}

const AREA: u32 = 20_000;

#[test]
fn a_province_takes_the_region_of_its_most_populous_cities() {
    let cities = cities(&[
        city_at(1, "Florence", (500, 500), 380_000, "IT\t\t16\tFI"),
        city_at(2, "Prato", (505, 500), 190_000, "IT\t\t16\tPO"),
        city_at(3, "Bologna", (510, 505), 390_000, "IT\t\t09\tBO"),
    ]);
    // Tuscany holds 570k of the 960k people inside the province.
    assert_eq!(
        names(&cities, &[(500, 500, AREA)]),
        [Some("Tuscany".to_owned())]
    );
}

#[test]
fn a_province_without_a_city_reaches_for_the_nearest_within_two_radii() {
    let cities = cities(&[city_at(1, "Siena", (500, 700), 50_000, "IT\t\t16\tSI")]);
    // The radius is about 80 tiles: 200 tiles away is out of reach, 130 is in.
    assert_eq!(names(&cities, &[(500, 500, AREA)]), [None]);
    assert_eq!(
        names(&cities, &[(500, 570, AREA)]),
        [Some("Tuscany".to_owned())]
    );
}

#[test]
fn an_unknown_region_code_leaves_the_province_unnamed() {
    let cities = cities(&[city_at(1, "Nowhere", (500, 500), 50_000, "IT\t\t99\t")]);
    assert_eq!(names(&cities, &[(500, 500, AREA)]), [None]);
}

#[test]
fn provinces_of_one_region_get_compass_qualifiers() {
    let cities = cities(&[
        city_at(1, "Lucca", (500, 100), 90_000, "IT\t\t16\tLU"),
        city_at(2, "Arezzo", (500, 900), 99_000, "IT\t\t16\tAR"),
        city_at(3, "Rome", (900, 500), 2_800_000, "IT\t\t12\tRM"),
    ]);
    let names = names(
        &cities,
        &[(500, 100, AREA), (500, 900, AREA), (900, 500, AREA)],
    );
    assert_eq!(
        names,
        [
            Some("North Tuscany".to_owned()),
            Some("South Tuscany".to_owned()),
            Some("Lazio".to_owned())
        ]
    );
}

#[test]
fn a_crowded_region_is_named_by_its_districts_and_names_stay_unique() {
    let cities = cities(&[
        city_at(1, "Florence", (200, 200), 380_000, "IT\t\t16\tFI"),
        city_at(2, "Pisa", (800, 200), 90_000, "IT\t\t16\tPI"),
        city_at(3, "Siena", (200, 800), 54_000, "IT\t\t16\tSI"),
        city_at(4, "Livorno", (800, 800), 160_000, "IT\t\t16\tLI"),
        city_at(5, "Empoli", (810, 810), 40_000, "IT\t\t16\tLI"),
    ]);
    let places = [
        (200, 200, AREA),
        (800, 200, AREA),
        (200, 800, AREA),
        (800, 800, AREA),
        (820, 800, AREA),
    ];
    let named = names(&cities, &places);
    assert_eq!(
        &named[..3],
        ["Florence", "Pisa", "Siena"].map(|name| Some(name.to_owned()))
    );
    // The last two provinces share Livorno's district and split west and east.
    assert_eq!(named[3].as_deref(), Some("West Livorno"));
    assert_eq!(named[4].as_deref(), Some("East Livorno"));
    let unique: BTreeSet<_> = named.iter().flatten().collect();
    assert_eq!(unique.len(), places.len());
}

#[test]
fn provinces_in_the_same_direction_take_numerals() {
    let cities = cities(&[city_at(1, "Lucca", (500, 500), 90_000, "IT\t\t16\tLU")]);
    let named = names(&cities, &[(500, 500, AREA), (500, 500, AREA)]);
    assert_eq!(named[0].as_deref(), Some("Tuscany"));
    assert_eq!(named[1].as_deref(), Some("Tuscany II"));
}

fn label(x: i32, y: i32) -> ProvinceLabel {
    ProvinceLabel {
        at: TileCoord::new(x, y),
        area: AREA,
        name: "Invented".to_owned(),
    }
}

fn view() -> ProvinceView {
    ProvinceView {
        samples: 4,
        borders: Vec::new(),
        cells: Vec::new(),
        labels: vec![label(500, 500), label(500, 1)],
    }
}

#[test]
fn labels_are_renamed_from_the_local_files_and_keep_their_name_without_them() {
    let geodata = tempfile::tempdir().unwrap();
    let mut unchanged = view();
    assert!(!name_provinces(&mut unchanged, &map(), geodata.path()));
    assert_eq!(unchanged, view());

    let row = city_at(1, "Florence", (500, 500), 380_000, "IT\t\t16\tFI");
    std::fs::write(geodata.path().join(GAZETTEER), row).unwrap();
    assert!(!name_provinces(&mut view(), &map(), geodata.path()));
    std::fs::write(
        geodata.path().join(ADMIN1),
        "IT.16\tTuscany\tTuscany\t3165361\n",
    )
    .unwrap();
    let mut renamed = view();
    assert!(name_provinces(&mut renamed, &map(), geodata.path()));
    assert_eq!(renamed.labels[0].name, "Tuscany");
    assert_eq!(renamed.labels[1].name, "Invented");
}
