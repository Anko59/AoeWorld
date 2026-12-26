use super::*;
use crate::gameplay_match::{history::History, saves};
use aoe_simulation::GameWorld;

#[test]
fn a_running_game_keeps_its_statistics_beside_the_saves() {
    let packages = tempfile::tempdir().unwrap();
    settle(packages.path());
    let (mut world, _) = GameWorld::default_with_village(aoe_core::Seed(5));
    let history = History::new(&mut world);
    let root = history.journal.as_ref().unwrap().root.path().to_owned();
    assert!(root.starts_with(packages.path().join(saves::FOLDER)));
    assert!(root.is_dir());
    let loaded = folder(".loaded-history-", None).unwrap();
    assert_eq!(
        loaded.path().parent(),
        root.parent(),
        "one folder per server"
    );
}

#[test]
fn a_starting_server_removes_what_stopped_ones_left_and_nothing_else() {
    let saves = tempfile::tempdir().unwrap();
    let game = |home: &Home| {
        let game = home.folder.path().join("aoe-statistics-1/0");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("rows"), "a long game").unwrap();
        game
    };
    let running = Home::open(saves.path()).unwrap();
    let played = game(&running);
    fs::write(saves.path().join("1-first.save"), "a save").unwrap();
    fs::create_dir(saves.path().join("1-first.statistics")).unwrap();
    // Stopped hard: its lock is open, its folder is still there.
    let stopped = Home::open(saves.path()).unwrap();
    let left = game(&stopped);
    let Home {
        folder,
        _runs: runs,
    } = stopped;
    let folder = folder.keep();
    drop(runs);
    // One that was stopped before it could lock its folder.
    let early = saves.path().join(".running-early");
    fs::create_dir(&early).unwrap();
    assert!(left.is_dir());

    let next = Home::open(saves.path()).unwrap();
    assert!(!folder.exists() && !early.exists());
    assert!(played.join("rows").is_file(), "that server still runs");
    assert!(next.folder.path().is_dir());
    assert!(saves.path().join("1-first.save").is_file());
    assert!(saves.path().join("1-first.statistics").is_dir());
}

#[test]
fn a_server_that_cannot_write_there_still_records_its_games() {
    let packages = tempfile::tempdir().unwrap();
    let saves = packages.path().join(saves::FOLDER);
    fs::write(&saves, "no folder").unwrap();
    assert!(Home::open(&saves).is_err());
    assert!(
        folder("aoe-statistics-", Some(&saves))
            .unwrap()
            .path()
            .is_dir()
    );
}
