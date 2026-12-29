use crate::agents::prune::built as prune;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

fn hash(n: u8) -> String {
    format!("{n:02x}").repeat(20)
}

/// A judge directory whose binary was built `age` ago.
fn judge(home: &Path, name: &str, age: Duration) -> PathBuf {
    let dir = home.join(name);
    fs::create_dir_all(&dir).expect("judge directory");
    let file = fs::File::create(dir.join("aoe-harness")).expect("binary");
    file.set_modified(SystemTime::now() - age).expect("mtime");
    dir
}

fn home() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("temporary directory");
    let home = temp.path().join("aoe-agent-hook");
    fs::create_dir(&home).expect("home");
    (temp, home)
}

const HOUR: Duration = Duration::from_secs(3600);

#[test]
fn keeps_the_judge_in_use_and_the_newest_other_and_removes_older() {
    let (_temp, home) = home();
    let current = judge(&home, &hash(1), 5 * HOUR);
    let newest = judge(&home, &format!("bootstrap-{}", hash(2)), 2 * HOUR);
    let old = judge(&home, &hash(3), 3 * HOUR);
    let oldest = judge(&home, &format!("bootstrap-{}", hash(4)), 9 * HOUR);
    assert_eq!(prune(&home, &hash(1)).unwrap(), 2);
    assert!(current.join("aoe-harness").is_file(), "the judge in use");
    assert!(newest.is_dir(), "the newest other judge");
    assert!(!old.exists() && !oldest.exists());
}

#[cfg(unix)]
#[test]
fn a_symlink_named_like_a_judge_is_not_followed() {
    let (temp, home) = home();
    judge(&home, &hash(1), 5 * HOUR);
    judge(&home, &hash(2), 6 * HOUR);
    let target = judge(temp.path(), "precious", 9 * HOUR);
    std::os::unix::fs::symlink(&target, home.join(hash(3))).expect("symlink");
    assert_eq!(prune(&home, &hash(1)).unwrap(), 0);
    assert!(target.join("aoe-harness").is_file());
}
