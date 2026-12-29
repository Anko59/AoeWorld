//! `aoe-harness game-score` end to end: real child processes at different
//! worker counts play small matches on a stored map package, and the runs
//! must agree on every hash and every order.
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};
use serde_json::Value;
use std::{path::Path, process::Command};

/// A small synthetic package in `directory`; its hash.
fn store_package(directory: &Path) -> String {
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).expect("package");
    let hash = package.content_hash_hex();
    aoe_server::bake_package_provinces(directory, &package).expect("province atlas");
    std::fs::write(
        directory.join(format!("{hash}.json")),
        serde_json::to_vec(&package).expect("package json"),
    )
    .expect("package written");
    hash
}

/// Runs the game score on a fresh package in a fresh directory.
fn game_score(arguments: &[&str]) -> (std::process::Output, Value, tempfile::TempDir) {
    let directory = tempfile::tempdir().expect("directory");
    let packages = directory.path().join("packages");
    std::fs::create_dir(&packages).expect("package directory");
    store_package(&packages);
    let out = directory.path().join("score.json");
    let output = Command::new(env!("CARGO_BIN_EXE_aoe-harness"))
        .arg("game-score")
        .args([
            "--package-directory",
            packages.to_str().expect("utf-8 path"),
        ])
        .args(["--seats", "3", "--hash-every", "5", "--sample-every", "20"])
        .args(["--out", out.to_str().expect("utf-8 path")])
        .args(arguments)
        .current_dir(directory.path())
        .output()
        .expect("the harness runs");
    let report = std::fs::read_to_string(&out)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    (output, report, directory)
}

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn scenario<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["scenarios"]
        .as_array()
        .and_then(|all| all.iter().find(|scenario| scenario["id"] == id))
        .unwrap_or_else(|| panic!("no scenario {id} in {report}"))
}

fn window<'a>(scenario: &'a Value, id: &str) -> &'a Value {
    scenario["windows"]
        .as_array()
        .and_then(|all| all.iter().find(|window| window["id"] == id))
        .unwrap_or_else(|| panic!("no window {id} in {scenario}"))
}

fn units_in(window: &Value) -> u64 {
    window["service"]["size"]["units"].as_u64().unwrap_or(0)
}

#[test]
fn game_score_natural_one_worker_and_three_workers_play_the_same_game() {
    let (output, report, _directory) = game_score(&[
        "--scenario",
        "natural",
        "--ticks",
        "150",
        "--workers",
        "1,3",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(report["schema"], 1);
    assert_eq!(report["scenarios"].as_array().map(Vec::len), Some(1));
    let natural = scenario(&report, "natural");
    assert_eq!(natural["determinism"]["holds"], true, "{report}");
    assert_eq!(natural["determinism"]["against"][0]["same_numbers"], true);
    let runs = natural["determinism"]["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["final_hash"], runs[1]["final_hash"]);
    assert!(
        runs[0]["orders"].as_u64().is_some_and(|n| n > 0),
        "no orders"
    );
    let whole = window(natural, "whole");
    assert_eq!(whole["to_tick"], 150);
    assert_eq!(natural["measured_at_workers"], 1);
    assert_eq!(runs[1]["workers"], 3);
    assert!(whole["cost"]["tick_seconds"].is_number());
    for name in [
        "arrival",
        "size",
        "planning",
        "management",
        "fights",
        "economy",
    ] {
        assert!(whole["service"][name].is_object(), "service.{name}");
    }
    let service = whole["service"].to_string();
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
            "clock data in service rows: {clock}"
        );
    }
    assert!(units_in(whole) > 0);
    assert!(
        whole["service"]["arrival"]["orders_given"]
            .as_u64()
            .is_some_and(|n| n > 0),
        "the units were given no movement order: {whole}"
    );
    assert!(
        whole["cost"]["tick_seconds"]
            .as_f64()
            .is_some_and(|seconds| seconds > 0.0)
    );
    assert_eq!(whole["cost"]["instructions"], Value::Null);
    assert_eq!(whole["efficiency"]["basis"], "wall_time");
    assert_eq!(runs[0]["workers"], 1);
    assert_eq!(runs[1]["workers"], 3);
    assert!(report.get("table").is_none() && natural.get("series").is_none());
}

#[test]
fn game_score_late_plays_the_recipe_at_a_scale_and_names_its_window() {
    let (output, report, _directory) = game_score(&[
        "--scenario",
        "late",
        "--late-percent",
        "5",
        "--workers",
        "1,2",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let late = scenario(&report, "late");
    assert_eq!(late["determinism"]["holds"], true, "{report}");
    assert_eq!(late["start"]["kind"], "late_game");
    assert_eq!(late["start"]["percent"], 5);
    let named = window(late, "late");
    assert!(named["from_tick"].as_u64().is_some_and(|from| from > 0));
    assert_eq!(named["to_tick"], late["ticks"]);
    let (_, fresh, _directory) =
        game_score(&["--scenario", "natural", "--ticks", "60", "--workers", "1"]);
    let plain = units_in(window(scenario(&fresh, "natural"), "whole"));
    assert!(
        units_in(named) > plain,
        "the recipe left {} units against {plain} of a fresh start",
        units_in(named)
    );
}

#[test]
fn game_score_two_runs_at_one_worker_count_agree() {
    let (output, report, _directory) = game_score(&[
        "--scenario",
        "natural",
        "--ticks",
        "100",
        "--workers",
        "2,2",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        scenario(&report, "natural")["determinism"]["holds"],
        true,
        "{report}"
    );
}

#[test]
fn game_score_without_orders_hashes_are_still_compared() {
    let (output, report, _directory) = game_score(&[
        "--scenario",
        "natural",
        "--ticks",
        "100",
        "--workers",
        "1,2",
        "--no-orders",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let natural = scenario(&report, "natural");
    assert_eq!(natural["determinism"]["runs"][0]["orders"], Value::Null);
    assert_eq!(natural["determinism"]["holds"], true, "{report}");
}

#[test]
fn unavailable_scenarios_produce_no_report() {
    for scenario in ["siege", "march", "battle"] {
        let (output, report, _) = game_score(&["--scenario", scenario, "--workers", "1"]);
        assert!(!output.status.success(), "{scenario} was played");
        assert!(stderr(&output).contains(scenario), "{}", stderr(&output));
        assert_eq!(report, Value::Null);
    }
}

#[test]
fn game_score_refuses_a_missing_package() {
    let directory = tempfile::tempdir().expect("directory");
    let output = Command::new(env!("CARGO_BIN_EXE_aoe-harness"))
        .args(["game-score", "--package-directory"])
        .arg(directory.path())
        .current_dir(directory.path())
        .output()
        .expect("the harness runs");
    assert!(!output.status.success());
}

#[test]
fn game_score_without_a_package_flag_plays_on_the_map_of_the_shared_home() {
    let directory = tempfile::tempdir().expect("directory");
    let home = directory.path().join("home");
    let packages = home.join("packages");
    std::fs::create_dir_all(&packages).expect("packages");
    store_package(&packages);
    let out = directory.path().join("score.json");
    let output = Command::new(env!("CARGO_BIN_EXE_aoe-harness"))
        .args(["game-score", "--scenario", "natural", "--ticks", "40"])
        .args(["--seats", "3", "--workers", "1"])
        .args(["--out", out.to_str().expect("utf-8 path")])
        .env("AOE_GAME_SCORE_HOME", &home)
        // CI keeps the package in `.cache/game-map/packages` (the game-map workflow restores it
        // there); the shared home is the default everywhere else.
        .env_remove("GITHUB_ACTIONS")
        .current_dir(directory.path())
        .output()
        .expect("the harness runs");
    assert!(output.status.success(), "{}", stderr(&output));
    let report: Value =
        serde_json::from_str(&std::fs::read_to_string(&out).expect("report")).expect("json");
    assert_eq!(
        report["header"]["package_directory"],
        packages.to_str().expect("utf-8")
    );
}
