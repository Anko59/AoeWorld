use super::*;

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
