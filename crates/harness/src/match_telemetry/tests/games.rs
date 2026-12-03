use super::read;
use crate::match_telemetry::tests::{client, server};
use serde_json::Value;
use std::{fs, time::Duration};

fn record(directory: &std::path::Path, world: &str, rows: &[Value]) {
    let folder = directory.join(world);
    fs::create_dir_all(&folder).unwrap();
    let text: Vec<String> = rows.iter().map(Value::to_string).collect();
    fs::write(folder.join("telemetry.jsonl"), text.join("\n")).unwrap();
}

#[test]
fn every_recorded_game_is_summed_whole_and_listed_newest_first() {
    let directory = tempfile::tempdir().unwrap();
    record(
        directory.path(),
        "00000000000000aa",
        &[
            server(60_000, 600, 10),
            client(60_000, 100, 17, 16.9, false),
        ],
    );
    // The second game is written later: it comes first.
    std::thread::sleep(Duration::from_millis(20));
    record(
        directory.path(),
        "00000000000000bb",
        &[
            server(60_000, 600, 10),
            client(60_000, 100, 17, 16.9, false),
            // A window later in the match: the whole game holds both.
            client(700_000, 2, 137, 1100.0, false),
        ],
    );
    // A folder without a log is not a game.
    fs::create_dir_all(directory.path().join("empty")).unwrap();
    let games = read(directory.path()).unwrap();
    assert_eq!(games.len(), 2);
    assert_eq!(games[0].world, "00000000000000bb");
    assert_eq!(games[0].windows.len(), 2);
    assert_eq!(games[0].client_reports, 2);
    assert_eq!(games[0].still.frames, 102);
    assert_eq!(games[0].still.over_100_ms, 2);
    assert_eq!(games[0].still.max_ms, Some(1100.0));
    assert_eq!(games[1].still.frames, 100);
    assert_eq!(games[1].still.over_50_ms, 0);
}

#[test]
fn a_broken_log_names_its_file() {
    let directory = tempfile::tempdir().unwrap();
    record(directory.path(), "broken", &[Value::String("no".into())]);
    let error = read(directory.path()).unwrap_err().to_string();
    assert!(error.contains("broken/telemetry.jsonl"), "{error}");
}
