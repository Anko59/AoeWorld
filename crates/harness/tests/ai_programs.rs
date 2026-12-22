//! Seats played by programs of their own (`ai-games --programs`): the same AI gives the same game
//! inside and outside the process, and a program that fails loses its seat instead of the game.
use serde_json::{Value, json};
use std::{path::Path, process::Command};

const HARNESS: &str = env!("CARGO_BIN_EXE_aoe-harness");

fn play(directory: &Path, arguments: &[&str]) -> Value {
    let out = directory.join("games.jsonl");
    let output = Command::new(HARNESS)
        .args(["ai-games", "--games", "1", "--seed", "5"])
        .args(["--side-tiles", "128", "--packages"])
        .arg(directory.join("maps"))
        .arg("--out")
        .arg(&out)
        .args(arguments)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap()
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
