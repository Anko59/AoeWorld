use super::{Pin, measured_window, modes, profile_details};
use crate::game_score::{counted::Counted, plan::Unwatched, profile::FunctionCost};
use serde_json::json;

#[test]
fn the_frozen_ref_checks_source_map_tick_and_unit_count() {
    let pin = Pin {
        run: 42,
        place: "england".to_owned(),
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
fn the_night_runs_rows_one_and_two_and_probes_are_optional() {
    let normal: Vec<_> = modes(false)
        .map(|row| (row.number, row.unwatched))
        .collect();
    assert_eq!(
        normal,
        [(1, Unwatched::AsPlayed), (2, Unwatched::AllWatched)]
    );
    let probes: Vec<_> = modes(true).map(|row| (row.number, row.unwatched)).collect();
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
