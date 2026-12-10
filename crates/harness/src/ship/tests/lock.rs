use super::run;
use crate::ship::lock::{self, Holder};
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn holder(branch: &str) -> Holder {
    Holder {
        worktree: format!("/work/{branch}"),
        branch: branch.into(),
        command: "make ship".into(),
        started: 1_791_900_000,
    }
}
fn take(path: &Path, branch: &str) -> crate::ship::Result<lock::ShipLock> {
    lock::acquire_at(path, &holder(branch))
}
fn lock_file() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("ship.lock");
    (temp, path)
}

#[test]
fn busy_ship_refuses_at_once_with_the_complete_holder() {
    let (_temp, path) = lock_file();
    let first = take(&path, "first").unwrap();
    let error = take(&path, "second").unwrap_err();
    assert_eq!(crate::jobs::lock::exit_code(error.as_ref()), 75);
    let text = error.to_string();
    for expected in [
        "busy:",
        "make ship",
        "first",
        "/work/first",
        "2026-10-13 14:00:00Z",
        "retry later",
    ] {
        assert!(text.contains(expected), "{text}");
    }
    drop(first);
    take(&path, "next").unwrap();
}

#[test]
fn status_is_read_only_and_ignores_a_dead_holders_record() {
    let (_temp, path) = lock_file();
    assert!(lock::status(&path).unwrap().is_none());
    let held = take(&path, "first").unwrap();
    assert_eq!(lock::status(&path).unwrap().unwrap().branch, "first");
    drop(held);
    assert!(lock::status(&path).unwrap().is_none());
    take(&path, "second").unwrap();
}

#[test]
fn ship_holder_child() {
    let Ok(path) = std::env::var("AOE_TEST_SHIP_HOLDER") else {
        return;
    };
    let held = take(Path::new(&path), "child").unwrap();
    let descendant = if std::env::var_os("AOE_TEST_SHIP_DESCENDANT").is_some() {
        // Reads the child's standard input, which the test keeps open: it ends
        // when the test does, whatever the load, and never on a timer.
        let mut command = Command::new("cat");
        command.stdin(Stdio::inherit()).stdout(Stdio::null());
        held.inherit_to(&mut command).unwrap();
        Some(command.spawn().unwrap())
    } else {
        None
    };
    println!("HELD {}", descendant.as_ref().map_or(0, |child| child.id()));
    // Held until the test closes or kills the process, not for a fixed time.
    std::io::copy(&mut std::io::stdin(), &mut std::io::sink()).unwrap();
}

fn child(path: &Path, descendant: bool) -> (std::process::Child, u32) {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "ship::tests::lock::ship_holder_child",
            "--nocapture",
        ])
        .env("AOE_TEST_SHIP_HOLDER", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    if descendant {
        command.env("AOE_TEST_SHIP_DESCENDANT", "1");
    }
    let mut child = command.spawn().unwrap();
    // `Child::wait` closes standard input, which would end the holder at once.
    // Leaked, the pipe stays open until this test process exits, and no longer.
    std::mem::forget(child.stdin.take());
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let pid = loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap() == 0 {
            let status = child.wait().unwrap();
            panic!("child never locked: {status}");
        }
        if let Some(pid) = line.trim().strip_prefix("HELD ") {
            break pid.parse().unwrap();
        }
    };
    (child, pid)
}

#[test]
fn kernel_releases_a_killed_ship_without_waiter_tickets() {
    let (_temp, path) = lock_file();
    let (mut child, _) = child(&path, false);
    take(&path, "other").unwrap_err();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(lock::status(&path).unwrap().is_none());
    take(&path, "next").unwrap();
}

#[test]
fn an_active_mutator_child_keeps_serialization_after_controller_death() {
    let (_temp, path) = lock_file();
    let (mut parent, descendant) = child(&path, true);
    parent.kill().unwrap();
    parent.wait().unwrap();
    let blocked = take(&path, "other");
    let _ = Command::new("kill")
        .args(["-KILL", &descendant.to_string()])
        .status();
    assert!(
        blocked.is_err(),
        "the mutation child must retain the descriptor"
    );
    // The bound only turns a lock that never frees into a failure, not a speed check.
    let begun = Instant::now();
    while lock::status(&path).unwrap().is_some() {
        assert!(
            begun.elapsed() < Duration::from_secs(600),
            "the lock was never freed"
        );
        thread::sleep(Duration::from_millis(10));
    }
    take(&path, "next").unwrap();
}

#[test]
fn worktrees_share_one_ship_lock() {
    let temp = tempfile::tempdir().unwrap();
    let main = temp.path().join("main");
    let other = temp.path().join("other");
    run(
        temp.path(),
        &["init", "-q", "-b", "dev", main.to_str().unwrap()],
    );
    run(&main, &["commit", "-q", "--allow-empty", "-m", "start"]);
    run(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            other.to_str().unwrap(),
        ],
    );
    assert_eq!(lock::path(&main).unwrap(), lock::path(&other).unwrap());
    let _held = lock::acquire(&main, "make ship").unwrap();
    let error = lock::acquire(&other, "make ship").unwrap_err().to_string();
    assert!(error.contains("busy:"));
    assert!(error.contains(main.to_str().unwrap()));
}

#[test]
fn only_ship_asks_for_the_ship_lock_and_a_duel_locks_its_worktree() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut users = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.components().any(|c| c.as_os_str() == "tests")
                && !path.ends_with("lock.rs")
                && !path.ends_with("tests.rs")
                && std::fs::read_to_string(&path)
                    .unwrap()
                    .contains("lock::acquire(")
            {
                users.push(
                    path.strip_prefix(&src)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    users.sort();
    assert_eq!(
        users,
        ["ship/check/mod.rs"],
        "only ship acquires the ship lock"
    );
}

#[test]
fn duels_lock_only_their_worktree_and_leave_the_ship_lock_free() {
    let temp = tempfile::tempdir().unwrap();
    let main = temp.path().join("main");
    let linked = temp.path().join("linked");
    std::fs::create_dir(&main).unwrap();
    run(&main, &["init", "-q"]);
    run(&main, &["commit", "--allow-empty", "-qm", "base"]);
    run(&main, &["worktree", "add", "-q", linked.to_str().unwrap()]);
    let here = lock::acquire_worktree(&main, "make duel").unwrap();
    let there = lock::acquire_worktree(&linked, "make duel").expect("a duel in another worktree");
    let ship = lock::acquire(&linked, "make ship").expect("a ship beside two duels");
    let again = lock::acquire_worktree(&main, "make duel");
    assert!(again.is_err(), "a second duel in the same worktree waits");
    drop((here, there, ship));
}
