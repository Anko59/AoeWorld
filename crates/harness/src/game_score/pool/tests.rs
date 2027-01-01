use super::*;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pooled(id: &str, good: bool) -> Pooled {
    Pooled {
        id: id.to_owned(),
        package_hash: "ab".repeat(32),
        good,
        villages: 100,
        necks: 3,
        why: String::new(),
    }
}

fn pool(schema: u16, recipe: u16, places: Vec<Pooled>) -> Pool {
    Pool {
        doc: String::new(),
        schema_version: schema,
        generation_recipe_version: recipe,
        places,
    }
}

fn two_places() -> Locations {
    Locations::parse(
        r#"{"doc": "", "recipe": {"schema_version": 1, "requested_side_meters": 960000,
            "compression": {"numerator": 240, "denominator": 1}, "year_ce": 600, "seed": 1,
            "reconstruction_profile": "circa600_v1"},
            "places": [
              {"id": "a", "name": "A", "center_latitude_e7": 390000000, "center_longitude_e7": 340000000},
              {"id": "b", "name": "B", "center_latitude_e7": 450000000, "center_longitude_e7": 105000000}
            ]}"#,
    )
    .expect("two places")
}

#[test]
fn the_committed_locations_are_about_fourteen_places_that_each_make_a_map_request() {
    let locations = Locations::read(&root()).expect("gates/benchmark/locations.json");
    assert!(
        (12..=16).contains(&locations.places.len()),
        "{}",
        locations.places.len()
    );
    let first = locations.request(&locations.places[0]);
    let anatolia: Value = serde_json::from_slice(
        &fs::read(root().join("qa/anatolia-map.json")).expect("anatolia request"),
    )
    .expect("json");
    assert_eq!(first, anatolia, "anatolia keeps the request of today's map");
}

#[test]
fn the_committed_pool_reads_and_names_only_listed_places() {
    let locations = Locations::read(&root()).expect("locations");
    let pool = Pool::read(&root()).expect("gates/benchmark/pool.json");
    for pooled in &pool.places {
        assert!(
            locations.places.iter().any(|place| place.id == pooled.id),
            "{} is in the pool but not in the locations",
            pooled.id
        );
    }
}

#[test]
fn a_place_listed_twice_or_badly_named_or_off_the_globe_is_refused() {
    let with = |places: &str| {
        Locations::parse(&format!(
            r#"{{"doc": "", "recipe": {{"schema_version": 1, "requested_side_meters": 960000,
                "compression": {{"numerator": 240, "denominator": 1}}, "year_ce": 600, "seed": 1,
                "reconstruction_profile": "circa600_v1"}}, "places": [{places}]}}"#
        ))
    };
    let place = |id: &str, lat: i64| {
        format!(
            r#"{{"id": "{id}", "name": "x", "center_latitude_e7": {lat}, "center_longitude_e7": 0}}"#
        )
    };
    assert!(
        with(&format!("{},{}", place("a", 0), place("a", 0)))
            .unwrap_err()
            .contains("twice")
    );
    assert!(with(&place("A b", 0)).unwrap_err().contains("lower-case"));
    assert!(with(&place("far", 1_000_000_000)).is_err());
}

#[test]
fn a_pool_of_another_recipe_says_plainly_that_it_no_longer_matches() {
    let (matches, line) = verdict(
        &two_places(),
        &pool(
            MAP_SCHEMA_VERSION,
            UNSCULPTED_RECIPE_VERSION - 1,
            Vec::new(),
        ),
    );
    assert!(!matches);
    assert!(
        line.contains("the pool no longer matches the map generator"),
        "{line}"
    );
    assert!(line.contains("make benchmark-pool"), "{line}");
}

#[test]
fn a_pool_that_misses_places_names_them_and_a_full_one_counts_the_good_starts() {
    let current = |places| pool(MAP_SCHEMA_VERSION, GENERATION_RECIPE_VERSION, places);
    let (matches, line) = verdict(&two_places(), &current(vec![pooled("a", true)]));
    assert!(!matches);
    assert!(
        line.contains("no map for 1 of the places") && line.contains("(b)"),
        "{line}"
    );
    let (matches, line) = verdict(
        &two_places(),
        &current(vec![pooled("a", true), pooled("b", false)]),
    );
    assert!(matches);
    assert!(line.contains("1 of 2 places give a good start"), "{line}");
}

#[test]
fn a_pool_of_an_older_recipe_the_game_still_plays_stays_valid_under_its_own_number() {
    let places = vec![pooled("a", true), pooled("b", true)];
    let old = pool(MAP_SCHEMA_VERSION, UNSCULPTED_RECIPE_VERSION, places);
    let (matches, line) = verdict(&two_places(), &old);
    assert!(matches, "{line}");
    assert!(
        line.contains(&format!("recipe {UNSCULPTED_RECIPE_VERSION}")),
        "{line}"
    );
    assert!(
        line.contains(&format!(
            "does not test new maps on recipe {GENERATION_RECIPE_VERSION}"
        )),
        "{line}"
    );
}

#[test]
fn a_partial_refresh_cannot_drop_places_from_an_older_recipe() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(POOL);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let old = pool(
        MAP_SCHEMA_VERSION,
        UNSCULPTED_RECIPE_VERSION,
        vec![pooled("a", true), pooled("b", true)],
    );
    let bytes = serde_json::to_vec(&old).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let error = make::pool_for_refresh(dir.path(), true).err().unwrap();
    assert!(error.to_string().contains("--place"));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert!(
        make::pool_for_refresh(dir.path(), false)
            .unwrap()
            .places
            .is_empty()
    );
}
