//! The whole harness surface, measured: every tracked file of the harness lane (`gates/lanes.json`)
//! changed alone in a pull request runs only the static legs, never e2e, the browser suite, the
//! game score, fuzzing or the performance job, unless it is the runner of one of those jobs
//! ([`RUNNERS`]): then it runs that job alone. The push to dev still runs every job.
use super::*;

/// The runners of the expensive jobs: a change to one runs its own job (perf and the game score
/// share code, so at most those two), never every job.
const RUNNERS: [&str; 18] = [
    ".github/actions/browser-share/**",
    "crates/harness/src/e2e.rs",
    "crates/harness/src/e2e/**",
    "crates/harness/src/ship/duel/output.rs",
    "crates/harness/src/browser_ports/**",
    "crates/harness/src/gates/flaky/mod.rs",
    "crates/harness/src/wasm_test/**",
    "crates/harness/src/perf*.rs",
    "crates/harness/src/perf*/**",
    "crates/harness/src/game_score/**",
    "crates/harness/src/game_map/mod.rs",
    "crates/harness/src/fuzz/**",
    "crates/harness/src/sdk_python/**",
    "gates/benchmark/**",
    "gates/e2e-tiers.json",
    "gates/movement-caps.json",
    "browser/**",
    "web/**",
];

const EXPENSIVE: [&str; 5] = [
    "e2e",
    "browser",
    "game-score",
    "fuzz-smoke",
    "target-performance",
];

#[test]
fn no_harness_file_runs_the_expensive_jobs_unless_it_is_their_runner() {
    let lanes = crate::lanes::Rules::load(&root()).expect("lanes");
    let tracked = Command::new("git")
        .arg("-C")
        .arg(root())
        .args(["ls-files", "-z"])
        .output()
        .expect("git ls-files");
    let mut offenders = Vec::new();
    for path in String::from_utf8_lossy(&tracked.stdout).split('\0') {
        if path.is_empty() || !lanes.harness(path) {
            continue;
        }
        let runner = RUNNERS
            .iter()
            .any(|g| crate::gates::registry::glob::glob(g, path));
        let decision = pull_request(&[path]);
        let ran: Vec<&str> = running(&decision)
            .into_iter()
            .filter(|job| EXPENSIVE.contains(job))
            .collect();
        if ran.is_empty() || (runner && ran.len() <= 2) {
            continue;
        }
        offenders.push(format!("{path}: {}", ran.join(", ")));
    }
    assert!(
        offenders.is_empty(),
        "{} harness files run expensive jobs:\n{}",
        offenders.len(),
        offenders.join("\n")
    );
}
