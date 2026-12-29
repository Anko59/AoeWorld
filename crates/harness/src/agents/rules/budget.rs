//! Whole suites and sweeps for agents and launched sessions: CI runs them on every
//! pull request, so an agent runs the focused form, or a coordinator lends one with
//! `make lease`. The lease is a file in the Git common directory, where agents
//! cannot write.
use crate::agents::context::{Context, Verdict};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Whole suites and sweeps: CI runs each on a pull request, a merge or a night.
pub(crate) const SUITES: &[&str] = &[
    "preflight",
    "preflight-checks",
    "preflight-unit",
    "test-unit",
    "test-harness",
    "test-wasm",
    "coverage",
    "fuzz-smoke",
    "fuzz-nightly",
    "test-exhaustive",
    "test-source-qualification",
    "test-geographic-matrix",
    "perf-bundle",
    "perf-full",
    "perf-stress",
    "perf-scale",
    "perf-soak-10",
    "perf-soak-30",
    "perf-soak-game",
    "perf-baseline-propose",
    "release-build",
    // It runs test-unit, test-wasm and test-e2e one after another.
    "test-client-memory",
    // Dozens of repeated browser runs: the `e2e-repeat` workflow runs them on GitHub.
    "test-e2e-repeat",
];
/// Targets the coordinator may also name.
pub(crate) const FOCUSED: &[&str] = &[
    "test-native-focused",
    "test-harness-focused",
    "test-wasm-focused",
    "test-e2e",
];

/// The longest lease a coordinator may grant.
pub(crate) const MAX_LEASE_MINUTES: u64 = 240;

pub(crate) fn check(context: &Context, target: &str) -> Verdict {
    if !context.budgeted() {
        return Ok(());
    }
    if target == "lease" {
        return Err(
            "a lease is the coordinator's decision: ask the session that launched you".into(),
        );
    }
    if !SUITES.contains(&target) || leased(&context.common, target, now()) {
        return Ok(());
    }
    Err(format!(
        "`make {target}` is a whole suite or sweep, and CI runs it on the pull request: run \
         the focused form (test-native-focused, test-harness-focused, test-wasm-focused, or \
         test-e2e with AOE_E2E_SPECS), then commit and report \
         back. Your coordinator can lend it with `make lease AOE_LEASE_TARGET={target}`"
    ))
}

pub(crate) fn lease_path(common: &Path, target: &str) -> PathBuf {
    common.join("aoe-ship/leases").join(target)
}

/// A lease file holds its expiry in Unix seconds, then who granted it.
pub(crate) fn leased(common: &Path, target: &str, now: u64) -> bool {
    fs::read_to_string(lease_path(common, target))
        .ok()
        .and_then(|text| text.lines().next()?.trim().parse::<u64>().ok())
        .is_some_and(|until| until > now)
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// `make lease`: let launched sessions run one whole suite for `minutes`.
pub(crate) fn grant(
    common: &Path,
    target: &str,
    minutes: u64,
    by: &str,
) -> Result<PathBuf, String> {
    if !SUITES.contains(&target) && !FOCUSED.contains(&target) {
        return Err(format!(
            "`{target}` needs no lease; leases cover {} and {}",
            SUITES.join(", "),
            FOCUSED.join(", ")
        ));
    }
    if !(1..=MAX_LEASE_MINUTES).contains(&minutes) {
        return Err(format!(
            "a lease lasts 1 to {MAX_LEASE_MINUTES} minutes, not {minutes}"
        ));
    }
    let path = lease_path(common, target);
    fs::create_dir_all(path.parent().ok_or("lease has no directory")?)
        .map_err(|e| e.to_string())?;
    fs::write(&path, format!("{}\n{by}\n", now() + minutes * 60)).map_err(|e| e.to_string())?;
    Ok(path)
}
