//! The released binary reads the real clocks only.
use super::command;
use nix::time::{ClockId, clock_gettime};
use std::{fs, os::unix::fs::PermissionsExt};

fn real_gap() -> i64 {
    clock_gettime(ClockId::CLOCK_BOOTTIME).unwrap().tv_sec()
        - clock_gettime(ClockId::CLOCK_MONOTONIC).unwrap().tv_sec()
}

#[test]
fn production_capture_ignores_the_simulated_gap_file() {
    // Outside a repository no gate registry is read and no job slot is taken.
    let root = tempfile::tempdir().unwrap();
    let simulated = root.path().join("simulated");
    let seen = root.path().join("seen");
    fs::write(&simulated, "300").unwrap();
    let cargo = root.path().join("cargo");
    fs::write(
        &cargo,
        "#!/bin/sh\nprintf %s \"$AOE_HARNESS_BOOT_GAP\" > \"$SEEN_GAP\"\n",
    )
    .unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let before = real_gap();
    let result = command(env!("CARGO_BIN_EXE_aoe-harness"))
        .current_dir(root.path())
        .env("PATH", format!("{}:/usr/bin:/bin", root.path().display()))
        .env("AOE_HARNESS_SIMULATED_GAP_FILE", &simulated)
        .env("SEEN_GAP", &seen)
        .arg("deny")
        .output()
        .unwrap();
    let after = real_gap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let actual: i64 = fs::read_to_string(&seen).unwrap().parse().unwrap();
    assert!(
        (before.min(after) - 1..=before.max(after) + 1).contains(&actual),
        "production gap {actual}s includes the simulated 300s; real gap was {before}..{after}s"
    );
}
