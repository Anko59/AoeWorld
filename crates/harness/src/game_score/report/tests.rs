use super::{Played, json, table};
use crate::game_score::Plan;
use crate::game_score::scenarios::{BATTLE, LATE, MARCH, NATURAL, Scenario};
use crate::game_score::tests::{hashes, minute, run, verdict, window};
use crate::game_score::windows::{Battle, Crossing};
use serde_json::{Value, json as value};
use std::path::PathBuf;

fn plan(scenario: &Scenario) -> Plan {
    Plan {
        package_directory: PathBuf::from("packages"),
        map_hash: "ce1c8d7e".repeat(8),
        scenario: scenario.id.to_owned(),
        seats: 100,
        ticks: scenario.ticks,
        seed: 1,
        late_percent: None,
        workers: 1,
        hash_every: scenario.hash_every,
        sample_every: scenario.sample_every,
        record_orders: true,
        count_slice: 0,
        snapshot_out: false,
        snapshot_in: None,
        stage_directory: std::path::PathBuf::new(),
        unwatched: Default::default(),
    }
}

/// A scenario as played at 1 and 4 workers, with the windows it names.
fn played(scenario: &'static Scenario, windows: &[(&str, u64, u64)], minutes: u64) -> Played {
    let build = |workers| {
        let mut one = run(workers, hashes(&[(0, "a"), (10, "b")]));
        one.scenario = scenario.id.to_owned();
        one.windows = windows
            .iter()
            .map(|&(id, from, to)| {
                let mut window = window(id, from, to);
                window.service.size.units = 3_209;
                window.service.arrival.orders_given = 41_000;
                window.service.arrival.marches.arrived = 12_345;
                window.service.arrival.marches_arrived_permille = Some(913);
                window.service.economy.delivered_total = 6_789;
                window
            })
            .collect();
        one.series = (1..=minutes).map(minute).collect();
        one
    };
    let (first, second) = (build(1), build(4));
    let (verdict, _) = verdict(&first, &second);
    Played {
        scenario,
        plan: plan(scenario),
        runs: vec![first, second],
        verdict,
    }
}

fn both() -> Vec<Played> {
    vec![
        played(
            &NATURAL,
            &[
                ("early", 1_000, 3_000),
                ("middle", 8_000, 10_000),
                ("whole", 0, 10_000),
            ],
            17,
        ),
        played(&LATE, &[("late", 20, 60), ("whole", 0, 60)], 1),
    ]
}

#[test]
fn the_table_for_the_pull_request_set_is_short_enough_for_a_comment() {
    let text = table("game score: 100 seats, seed 1, map ce1c8d7e", &both());
    let lines = text.lines().count();
    assert!(lines <= 62, "{lines} lines:\n{text}");
    let widest = text.lines().map(str::len).max().unwrap_or(0);
    assert!(widest <= 110, "a line is {widest} characters wide");
}

#[test]
fn the_json_has_a_schema_a_header_and_scenarios_with_windows_series_and_determinism() {
    let played = both();
    let text = table("title", &played);
    let report = json(value!({ "revision": "abc" }), &played, &text);
    assert_eq!(report["schema"], 1);
    assert_eq!(report["header"]["revision"], "abc");
    let scenarios = report["scenarios"].as_array().expect("scenarios");
    let ids: Vec<_> = scenarios
        .iter()
        .map(|s| s["id"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(ids, ["natural", "late"]);
    let natural = &scenarios[0];
    assert_eq!(natural["ticks"], 10_000);
    assert_eq!(natural["measured_at_workers"], 1);
    assert_eq!(natural["start"]["kind"], "fresh");
    assert_eq!(scenarios[1]["start"]["kind"], "late_game");
    assert_eq!(scenarios[1]["start"]["percent"], 100);
    let windows = natural["windows"].as_array().expect("windows");
    let names: Vec<_> = windows
        .iter()
        .map(|w| w["id"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(names, ["early", "middle", "whole"]);
    let early = &windows[0];
    assert_eq!(
        (early["from_tick"].as_u64(), early["to_tick"].as_u64()),
        (Some(1_000), Some(3_000))
    );
    for part in ["service", "cost", "efficiency"] {
        assert!(early[part].is_object(), "{part}");
    }
    assert_eq!(natural["series"].as_array().map(Vec::len), Some(17));
    assert_eq!(natural["determinism"]["holds"], true);
    assert_eq!(
        natural["determinism"]["runs"].as_array().map(Vec::len),
        Some(2)
    );
    assert_eq!(natural["determinism"]["runs"][1]["workers"], 4);
    assert_eq!(report["table"].as_str(), Some(text.as_str()));
}

#[test]
fn numbers_of_the_game_and_numbers_of_the_clock_live_in_separate_objects() {
    let played = both();
    let report = json(Value::Null, &played, "");
    let early = &report["scenarios"][0]["windows"][0];
    let service = early["service"].to_string();
    for clock in [
        "tick_seconds",
        "tick_ms",
        "peak_memory",
        "resident",
        "nanos",
        "instructions",
    ] {
        assert!(
            !service.contains(clock),
            "{clock} is in the deterministic numbers"
        );
    }
    assert!(early["cost"]["tick_seconds"].is_number());
    assert_eq!(early["cost"]["instructions"], Value::Null);
    for part in [
        "size",
        "arrival",
        "planning",
        "management",
        "fights",
        "economy",
    ] {
        assert!(early["service"][part].is_object(), "service.{part}");
    }
    let minute = &report["scenarios"][0]["series"][0];
    assert_eq!(minute["minute"], 1);
    assert!(minute["service"].is_object() && minute["cost"].is_object());
}

#[test]
fn staged_reports_distinguish_marches_from_battles() {
    let mut march = played(&MARCH, &[("crossing", 0, 2_400)], 1);
    let mut battle = played(&BATTLE, &[("crossing", 0, 4_500)], 1);
    for game in [&mut march, &mut battle] {
        for run in &mut game.runs {
            run.windows[0].service.choke = Some(Crossing {
                crossed: 800,
                ..Crossing::default()
            });
        }
    }
    for run in &mut battle.runs {
        run.windows[0].service.battle = Some(Battle {
            fought: 770,
            ..Battle::default()
        });
    }
    let report = json(value!({}), &[march, battle], "table");
    let march = &report["scenarios"][0];
    assert_eq!(march["start"]["kind"], "staged");
    assert_eq!(march["start"]["units"], 800);
    assert_eq!(march["start"]["attack"], false);
    assert_eq!(march["start"]["armies"][0]["from"], "Near");
    let battle = &report["scenarios"][1];
    assert_eq!(battle["start"]["attack"], true);
    assert_eq!(battle["windows"][0]["service"]["battle"]["fought"], 770);
    let window = &march["windows"][0]["service"];
    assert_eq!(window["choke"]["crossed"], 800);
    assert!(window.get("battle").is_none(), "one army: no battle");
    let natural = json(
        value!({}),
        &[played(&NATURAL, &[("early", 1_000, 3_000)], 2)],
        "t",
    );
    assert!(
        natural["scenarios"][0]["windows"][0]["service"]
            .get("choke")
            .is_none()
    );
}
