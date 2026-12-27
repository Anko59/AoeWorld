//! Admission refusals and overloaded deadlines stop immediately; a build-pool
//! refusal inside a gate waits, then is unavailable; suspend cleanup retries.
use super::{GateResult, GateVerdict, Retry, in_ci, run_gates_retrying};
use crate::{gates::registry::Gate, jobs::JobEnv, process::load::Load};
use std::{fs, path::Path};

mod suspend;
const OVERLOADED: Load = Load {
    one: 30.0,
    five: 25.0,
    fifteen: 20.0,
    cores: 12,
};

fn gate(command: &str) -> Gate {
    serde_json::from_value(serde_json::json!({
        "id":"slow", "command":command, "requires":[], "select":"fixture",
        "evidence":"exit status", "suites":["static"], "cadences":["preflight"],
        "budget_s":1, "static":false, "long":false, "capabilities":[], "blocks":[]
    }))
    .unwrap()
}
fn runs(dir: &Path) -> usize {
    fs::read_to_string(dir.join("count")).map_or(0, |text| text.lines().count())
}
fn policy() -> Retry {
    Retry {
        load: Box::new(|| Some(OVERLOADED)),
        busy_pause: std::time::Duration::ZERO,
        busy_budget: std::time::Duration::ZERO,
    }
}
fn run_one(dir: &Path, command: &str, retry: &Retry) -> GateResult {
    run_gates_retrying(
        dir,
        &[&gate(command)],
        &JobEnv::default(),
        crate::jobs::hold,
        retry,
    )
    .remove(0)
}

#[test]
fn a_cold_loader_has_its_own_clock_and_must_succeed_before_the_report() {
    let dir = tempfile::tempdir().unwrap();
    let run = |recipe: &str| {
        fs::write(
            dir.path().join("Makefile"),
            format!("fixtures-loader:\n\t@{recipe}\n"),
        )
        .unwrap();
        let mut report = gate("echo report >> count");
        report.id = "check-fixtures-report".into();
        run_gates_retrying(
            dir.path(),
            &[&report],
            &JobEnv::default(),
            crate::jobs::hold,
            &policy(),
        )
        .remove(0)
    };
    let failed = run("false");
    assert_eq!(failed.verdict, GateVerdict::Fail);
    assert!(failed.summary.contains("preparing fixture loader"));
    assert_eq!(runs(dir.path()), 0);
    // The test gate has a one-second budget.
    assert_eq!(run("sleep 1.1").verdict, GateVerdict::Pass);
    assert_eq!(runs(dir.path()), 1);
}

#[test]
fn overloaded_deadlines_fail_once_without_a_load_wait_or_budget_change() {
    let dir = tempfile::tempdir().unwrap();
    let result = run_one(dir.path(), "echo run >> count; sleep 3", &policy());
    assert_eq!(result.verdict, GateVerdict::Fail);
    assert_eq!(runs(dir.path()), 1);
    assert!(result.attempts.is_empty());
    assert!(
        result.summary.contains("over its 1s budget"),
        "{}",
        result.summary
    );
    assert!(result.summary.contains("overloaded"), "{}", result.summary);
}

#[test]
fn admission_refusal_stops_the_gate_sequence_without_starting_any_command() {
    fn busy(_: &Path, _: &str, _: &JobEnv) -> crate::jobs::Result<crate::jobs::guard::Guard> {
        Err(Box::new(crate::jobs::lock::Busy(
            "make coverage on other in /work/other (started now)".into(),
        )))
    }
    let dir = tempfile::tempdir().unwrap();
    let first = gate("echo run >> count");
    let mut second = gate("echo run >> count");
    second.id = "second".into();
    let started = std::time::Instant::now();
    let results = run_gates_retrying(
        dir.path(),
        &[&first, &second],
        &JobEnv::default(),
        busy,
        &policy(),
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(
        results.len(),
        1,
        "refusal stops and reports without further work"
    );
    assert_eq!(results[0].verdict, GateVerdict::Unavailable);
    assert!(results[0].summary.contains("busy: make coverage"));
    assert_eq!(runs(dir.path()), 0);
}

#[test]
fn ci_detection_uses_nonempty_ci_markers() {
    assert!(in_ci(
        |name| (name == "GITHUB_ACTIONS").then(|| "true".into())
    ));
    assert!(in_ci(|name| (name == "CI").then(|| "1".into())));
    assert!(!in_ci(|_| None));
    assert!(!in_ci(|name| (name == "CI").then(String::new)));
}

#[test]
fn timeline_reports_one_gate_attempt_and_no_load_wait() {
    let (_temp, root) = crate::ship::tests::fixture("true");
    let result = run_one(&root, "echo run >> count; sleep 3", &policy());
    assert_eq!(result.verdict, GateVerdict::Fail);
    let text = fs::read_to_string(root.join(".git/aoe-ship/timeline/feature.jsonl")).unwrap();
    let entries: Vec<serde_json::Value> = text
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|e| e["stage"] == "gate/slow"));
    assert_eq!(entries[1]["detail"]["timed_out"], true);
}

const REFUSED: &str = "echo run >> count; echo 'build pool busy: /w already runs 2 build containers, retry later' >&2; exit 75";

#[test]
fn a_build_pool_refusal_is_unavailable_never_red() {
    let dir = tempfile::tempdir().unwrap();
    let result = run_one(dir.path(), REFUSED, &policy());
    assert_eq!(
        result.verdict,
        GateVerdict::Unavailable,
        "{}",
        result.summary
    );
    assert!(
        result.summary.contains("build pool stayed busy"),
        "{}",
        result.summary
    );
    assert_eq!(runs(dir.path()), 1);
}

#[test]
fn a_gate_the_pool_refused_reruns_until_admitted() {
    let dir = tempfile::tempdir().unwrap();
    let retry = Retry {
        busy_budget: std::time::Duration::from_millis(30),
        busy_pause: std::time::Duration::from_millis(10),
        ..policy()
    };
    // Refused on the first run, admitted on the second.
    let command = format!("if [ -f count ]; then echo run >> count; exit 0; fi; {REFUSED}");
    let result = run_one(dir.path(), &command, &retry);
    assert_eq!(result.verdict, GateVerdict::Pass, "{}", result.summary);
    assert_eq!(runs(dir.path()), 2);
}

#[test]
fn a_real_failure_that_mentions_no_pool_is_red_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let retry = Retry {
        busy_budget: std::time::Duration::from_secs(60),
        busy_pause: std::time::Duration::from_secs(60),
        ..policy()
    };
    let result = run_one(dir.path(), "echo run >> count; exit 75", &retry);
    assert_eq!(result.verdict, GateVerdict::Fail);
    assert_eq!(runs(dir.path()), 1);
}
