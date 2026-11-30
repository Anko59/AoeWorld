use super::*;
use crate::game_score::pool::{Pool, Pooled};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_committed_stages_are_early_middle_and_late_in_tick_order() {
    let stages = Stages::read(&root()).expect("gates/benchmark/stages.json");
    let ticks: Vec<(&str, u64)> = stages
        .stages
        .iter()
        .map(|stage| (stage.id.as_str(), stage.tick))
        .collect();
    assert_eq!(
        ticks,
        [("early", 18_000), ("middle", 72_000), ("late", 216_000)]
    );
    assert_eq!(
        (stages.settle, stages.measure, stages.seats),
        (1_200, 600, 100)
    );
    assert!(
        stages.jobs <= 4 && stages.job_minutes < 360,
        "a GitHub job lasts 6 hours"
    );
}

#[test]
fn stages_out_of_order_are_refused() {
    let text = r#"{"doc": "", "stages": [{"id": "b", "tick": 2}, {"id": "a", "tick": 1}],
        "settle": 1, "measure": 1, "seats": 2, "jobs": 1, "job_minutes": 1}"#;
    assert!(
        Stages::parse(text)
            .unwrap_err()
            .contains("growing tick order")
    );
}

#[test]
fn the_place_of_the_day_turns_through_the_good_places_only() {
    let locations = Locations::read(&root()).expect("locations");
    let pooled = |id: &str, good: bool| Pooled {
        id: id.to_owned(),
        package_hash: String::new(),
        good,
        villages: 100,
        necks: 3,
        why: String::new(),
    };
    let ids: Vec<&str> = locations.places.iter().map(|p| p.id.as_str()).collect();
    let pool = Pool {
        doc: String::new(),
        schema_version: 1,
        generation_recipe_version: 5,
        places: vec![
            pooled(ids[0], true),
            pooled(ids[1], false),
            pooled(ids[2], true),
        ],
    };
    let days: Vec<Option<String>> = (0..4)
        .map(|day| place_of_the_day(&locations, &pool, day))
        .collect();
    let expected = |id: &str| Some(id.to_owned());
    assert_eq!(
        days,
        [
            expected(ids[0]),
            expected(ids[2]),
            expected(ids[0]),
            expected(ids[2])
        ]
    );
    let none = Pool {
        places: Vec::new(),
        ..pool
    };
    assert_eq!(place_of_the_day(&locations, &none, 0), None);
}
