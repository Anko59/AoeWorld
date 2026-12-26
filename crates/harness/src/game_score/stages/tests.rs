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

/// One job of the nightly game's workflow, up to the next one.
fn nightly_job(name: &str) -> String {
    let path = root().join(".github/workflows/benchmark-nightly.yml");
    let text = fs::read_to_string(path).unwrap();
    let from = text.split_once(&format!("\n  {name}:\n")).unwrap().1;
    let lines = from.lines().take_while(|line| {
        line.is_empty() || line.starts_with("    ") || line.trim_start().starts_with('#')
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[test]
fn only_the_film_leaves_the_film_job_and_it_gets_no_key() {
    let film = nightly_job("film");
    for forbidden in ["secrets", "github.token", "GH_TOKEN", "write", "cache/save"] {
        assert!(!film.contains(forbidden), "{forbidden}");
    }
    let sent: Vec<&str> = film
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with(".cache/nightly-film"))
        .collect();
    assert_eq!(
        sent,
        [
            ".cache/nightly-film/film.mp4",
            ".cache/nightly-film/still.jpg",
            ".cache/nightly-film/film.json"
        ]
    );
    // The lists and the notes say where every realm stands on the map: no job uploads them.
    let path = root().join(".github/workflows/benchmark-nightly.yml");
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text.matches("upload-artifact").count(), 1);
    assert!(!text.contains("pull_request"));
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

#[test]
fn an_archive_is_named_from_its_place_and_hash() {
    assert_eq!(
        nightly::archive_name("levant", &"ab".repeat(32)),
        "levant-abababababababab.tar.gz"
    );
}

#[test]
fn the_morning_summary_lists_each_stage_and_says_when_the_chain_stopped_short() {
    let stored = |stage: &str, tick: u64| Stored {
        place: "levant".to_owned(),
        package_hash: "cd".repeat(32),
        commit: "ef".repeat(20),
        stage: stage.to_owned(),
        tick,
        list: aoe_simulation::StageList {
            version: aoe_simulation::STAGE_VERSION,
            tick: 0,
            players: Vec::new(),
            buildings: Vec::new(),
            units: Vec::new(),
        },
    };
    let done = nightly::summary(&[stored("early", 18_000), stored("middle", 72_000)]);
    assert!(done.contains("Place `levant`"), "{done}");
    assert!(
        done.contains("| early | 18000 |") && done.contains("| middle | 72000 |"),
        "{done}"
    );
    assert!(!done.contains("ran out of jobs"));
    let short = nightly::summary(&[stored("early", 18_000), stored("checkpoint", 50_000)]);
    assert!(short.contains("ran out of jobs"), "{short}");
    assert!(nightly::summary(&[]).contains("No stage was written"));
}

#[test]
fn a_saved_game_is_written_for_the_map_its_card_names() {
    let hash = "2636a423d42c01b6589d1603f895dad2f7aed48558e0be7796408471d462dc8a";
    let card = format!(r#"{{"id": "eurasia-11-30", "map_hash": "{hash}", "tick": 72000}}"#);
    assert_eq!(super::save::map_hash(&card).unwrap(), hash);
    assert!(super::save::map_hash(r#"{"id": "x"}"#).is_err());
}
