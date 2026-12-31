use super::{Night, Pin, current_names, measured_window, modes, profile_details};
use crate::game_score::{counted::Counted, plan::Unwatched, profile::FunctionCost};
use serde_json::json;

#[test]
fn the_frozen_ref_checks_source_map_tick_and_unit_count() {
    let pin = Pin {
        place: "england".to_owned(),
        nightly_rows: 2,
        pre_captain_titles: false,
        run: 42,
        package_hash: "map".to_owned(),
        commit: "source".to_owned(),
        tick: 216_000,
        units: 0,
    };
    let source = json!({
        "place": "england", "package_hash": "map", "commit": "source", "stage": "late",
        "tick": 216_000, "list": {"version": aoe_simulation::STAGE_VERSION, "tick": 175_000, "players": [], "buildings": [], "units": []}
    });
    assert_eq!(pin.asset_name(), "reference-england-42-late.json");
    assert!(pin.check(source.to_string().as_bytes()).is_ok());
    for (field, value) in [
        ("place", json!("another-place")),
        ("package_hash", json!("another-map")),
        ("commit", json!("another-commit")),
        ("stage", json!("middle")),
        ("tick", json!(215_999)),
    ] {
        let mut wrong = source.clone();
        wrong[field] = value;
        assert!(pin.check(wrong.to_string().as_bytes()).is_err(), "{field}");
    }
    let pin = Pin { units: 1, ..pin };
    assert!(pin.check(source.to_string().as_bytes()).is_err());
}

#[test]
fn an_older_list_gets_the_current_names_of_its_officers() {
    let list = |kinds: [&str; 3]| json!(kinds.map(|kind| json!({"kind": kind}))).to_string();
    let current = list(["Captain", "Admiral", "HighAdmiral"]);
    assert_eq!(
        current_names(list(["General", "Captain", "Admiral"]), true),
        current
    );
    assert_eq!(current_names(current.clone(), false), current);
    let new = list(["General", "Captain", "Admiral"]);
    assert_eq!(current_names(new.clone(), false), new);
}

#[test]
fn a_night_runs_the_rows_its_pin_asks_for_and_probes_are_optional() {
    assert_eq!(
        modes(1, false).map(|row| row.number).collect::<Vec<_>>(),
        [1]
    );
    let normal: Vec<_> = modes(2, false)
        .map(|row| (row.number, row.unwatched))
        .collect();
    assert_eq!(
        normal,
        [(1, Unwatched::AsPlayed), (2, Unwatched::AllWatched)]
    );
    let probes: Vec<_> = modes(1, true)
        .map(|row| (row.number, row.unwatched))
        .collect();
    assert_eq!(
        probes,
        [
            (1, Unwatched::AsPlayed),
            (2, Unwatched::AllWatched),
            (3, Unwatched::Still),
            (4, Unwatched::NoEconomy),
        ]
    );
}

#[test]
fn the_daily_line_requires_a_count_of_the_measure_window() {
    let mut report = json!({"scenarios": [{"windows": [
        {"id": "whole", "cost": {"counted": {"per_tick": 500, "per_tick_main": 190}}},
        {"id": "measure", "cost": {"counted": {"per_tick": 100, "per_tick_main": 19}}},
    ]}]});
    assert_eq!(
        measured_window(&report).expect("counted measure window")["cost"]["counted"]["per_tick"],
        100
    );
    report["scenarios"][0]["windows"][1]["cost"]["counted"] = serde_json::Value::Null;
    assert!(measured_window(&report).is_err());
}

#[test]
fn the_reference_summary_renders_the_counted_report_profile() {
    let counted = Counted {
        per_tick: 700,
        per_tick_main: Some(100),
        functions: vec![FunctionCost {
            name: "example::move::<Unit>".to_owned(),
            file: "crates/simulation/src/movement.rs".to_owned(),
            instructions: 500,
        }],
        ..Counted::default()
    };
    let report = json!({"scenarios": [{"id": "stage-late", "windows": [
        {"id": "measure", "from_tick": 1200, "cost": {"counted": counted}},
    ]}]});
    let summary = profile_details(&report).expect("the counted report has a profile");
    assert!(summary.contains("stage-late / measure (first tick 1201)"));
    assert!(summary.contains("example::move::&lt;Unit&gt;"));
    assert!(summary.contains("crates/simulation/src/movement.rs</code> | 500 |"));
    assert!(profile_details(&json!({"scenarios": []})).is_err());
}

fn night(run: u64, list: &str, per_tick: u64) -> Night {
    Night {
        run,
        place: "pannonia".to_owned(),
        list: list.to_owned(),
        sha: format!("sha{run}"),
        units: 179_432,
        per_tick,
        over: 210,
    }
}

#[test]
fn a_night_is_not_compared_with_nights_that_counted_over_another_span() {
    let side_by_side = |run| Night {
        over: 0,
        ..night(run, "a", 100)
    };
    assert_eq!(
        night(3, "a", 200).dearer(&[side_by_side(1), side_by_side(2)]),
        None
    );
    let also_spread = [side_by_side(1), night(2, "a", 100)];
    assert!(night(3, "a", 200).dearer(&also_spread).is_some());
}

#[test]
fn a_night_is_read_back_from_its_comment() {
    let night = night(7, "list", 728_676_247);
    let body = format!(
        "The frozen late game. [Nightly run 7](x).\n\n{}",
        night.mark().expect("a night is plain JSON")
    );
    assert_eq!(Night::read(&body), Some(night));
    assert_eq!(Night::read("Row 1 counted 5 instructions/tick."), None);
    assert_eq!(Night::read("<!-- late-game-night {} -->"), None);
}

#[test]
fn a_night_a_tenth_dearer_than_the_cheapest_of_the_last_seven_is_told() {
    let steady: Vec<_> = (1..=9).map(|run| night(run, "list", 1_000)).collect();
    assert_eq!(night(10, "list", 1_099).dearer(&steady), None);
    let words = night(10, "list", 1_100)
        .dearer(&steady)
        .expect("a tenth more");
    assert!(words.contains("10 % more than on `sha"), "{words}");

    // Slow growth adds up: no single night is a tenth dearer than the one before it.
    let growing: Vec<_> = (1..=5)
        .map(|run| night(run, "list", 960 + 40 * run))
        .collect();
    let words = night(6, "list", 1_200)
        .dearer(&growing)
        .expect("a fifth more");
    assert!(words.contains("20 % more than on `sha1`"), "{words}");

    // A cost that was meant is the normal one after seven nights, in whatever order they come.
    let mut meant = vec![night(1, "list", 500)];
    meant.extend((2..=8).rev().map(|run| night(run, "list", 1_000)));
    assert_eq!(night(9, "list", 1_000).dearer(&meant), None);

    // Another list is another game, and a run tried again is not compared with itself.
    assert_eq!(night(10, "new list", 9_000).dearer(&steady), None);
    assert_eq!(night(1, "list", 9_000).dearer(&steady), None);
}
