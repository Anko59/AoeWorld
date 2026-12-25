//! Seats played by programs of their own (`ai-games --programs`): the same AI gives the same game
//! inside and outside the process, and a program that fails loses its seat instead of the game.
use serde_json::{Value, json};
use std::{path::Path, process::Command};

const HARNESS: &str = env!("CARGO_BIN_EXE_aoe-harness");

fn play(directory: &Path, arguments: &[&str]) -> Value {
    let maps = directory.join("maps");
    let small = ["--side-tiles", "128", "--packages", maps.to_str().unwrap()];
    play_on(directory, &[&small[..], arguments].concat())
}

fn play_on(directory: &Path, arguments: &[&str]) -> Value {
    let out = directory.join("games.jsonl");
    let output = run(&out, arguments);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap()
}

fn run(out: &Path, arguments: &[&str]) -> std::process::Output {
    Command::new(HARNESS)
        .args(["ai-games", "--games", "1", "--seed", "5", "--out"])
        .arg(out)
        .args(arguments)
        .output()
        .unwrap()
}

fn programs(directory: &Path, seats: Value) -> String {
    let path = directory.join("programs.json");
    std::fs::write(&path, seats.to_string()).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn todays_ai_plays_the_same_game_as_a_program_of_its_own() {
    let directory = tempfile::tempdir().unwrap();
    let length = ["--ticks", "600", "--sample-ticks", "300"];
    let inside = play(directory.path(), &length);
    let seat = json!({"command": [HARNESS, "ai-seat"]});
    let path = programs(directory.path(), json!([seat, seat]));
    let outside = play(
        directory.path(),
        &[&length[..], &["--programs", &path]].concat(),
    );
    assert_eq!(inside["result"], outside["result"]);
    for seat in outside["programs"]["seats"].as_array().unwrap() {
        assert!(seat["orders"].as_u64().unwrap() > 0, "{seat}");
        assert!(seat.get("forfeit").is_none(), "{seat}");
    }
}

#[test]
fn a_failing_or_silent_program_forfeits_and_the_game_ends_for_the_other() {
    for failing in [json!(["/bin/false"]), json!(["/bin/sleep", "60"])] {
        let directory = tempfile::tempdir().unwrap();
        let path = programs(
            directory.path(),
            json!([{"command": failing}, {"command": [HARNESS, "ai-seat"]}]),
        );
        let game = play(
            directory.path(),
            &[
                "--ticks",
                "600",
                "--sample-ticks",
                "50",
                "--programs",
                &path,
                "--answer-seconds",
                "2",
            ],
        );
        let seats = &game["programs"]["seats"];
        assert!(seats[0]["forfeit"][1].is_string(), "{seats}");
        assert!(seats[1].get("forfeit").is_none(), "{seats}");
        assert!(game["result"]["ended_at_tick"].as_u64().unwrap() <= 100);
    }
}

#[test]
fn a_game_goes_on_from_the_end_of_another() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    let maps = home.join("maps");
    std::fs::create_dir_all(&maps).unwrap();
    let hash = aoe_server::HeadlessMatch::store_square_package(&maps, 640, 3).unwrap();
    let source = maps.join(format!("{hash}.json"));
    let seat = json!({"command": [HARNESS, "ai-seat"]});
    let path = programs(home, json!([seat, seat]));
    let end = home.join("end");
    let on = [
        "--source-package",
        source.to_str().unwrap(),
        "--cut",
        "64,96,320,288",
        "--programs",
        &path,
        "--ticks",
        "900",
        "--sample-ticks",
        "300",
    ];
    let first = play_on(
        home,
        &[&on[..], &["--save-end", end.to_str().unwrap()]].concat(),
    );
    let beside = std::fs::read(home.join("end.json")).unwrap();
    let told: Value = serde_json::from_slice(&beside).unwrap();
    assert_eq!(told, json!({"tick": 900, "seats": [0, 1]}));

    let further = [&on[..], &["--from-end", end.to_str().unwrap()]].concat();
    let next = play_on(home, &further);
    assert_eq!(next["result"]["ended_at_tick"], 1800);
    let left = first["result"]["series"].as_array().unwrap();
    let found = next["result"]["series"].as_array().unwrap();
    assert_eq!(found[0]["tick"], 900);
    for (was, is) in [0, 1].map(|n| (&left.last().unwrap()["seats"][n], &found[0]["seats"][n])) {
        assert_eq!(was["census"], is["census"], "every unit is there again");
    }
    for seat in next["programs"]["seats"].as_array().unwrap() {
        assert!(seat["orders"].as_u64().unwrap() > 0, "{seat}");
        assert!(seat.get("forfeit").is_none(), "{seat}");
    }
    let again = play_on(home, &further);
    assert_eq!(
        again["result"], next["result"],
        "the same end, the same game"
    );
    assert_eq!(again["programs"]["waste"], next["programs"]["waste"]);

    let three = programs(home, json!([seat, seat, seat]));
    let wrong = [&further[..], &["--seats", "3", "--programs", &three]].concat();
    let refused = run(&home.join("unused"), &wrong);
    assert!(!refused.status.success(), "three programs for two realms");
}
