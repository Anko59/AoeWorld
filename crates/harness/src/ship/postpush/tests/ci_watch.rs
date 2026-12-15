//! `make ship-watch`: an agent learns of the first failed CI job when it fails, not when the
//! whole run ends (the `static (checks)` leg fails minutes before the e2e shards finish).
use super::ci_alongside::setup;
use crate::ship::postpush::ci::watch;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(30);

fn jobs(world: &super::stub::World, name: &str, list: serde_json::Value) {
    world.answer(name, &serde_json::json!([{ "jobs": list }]).to_string());
}

fn job(id: u64, name: &str, conclusion: Option<&str>, failed_step: &str) -> serde_json::Value {
    let status = if conclusion.is_some() {
        "completed"
    } else {
        "in_progress"
    };
    let step =
        |name: &str, conclusion: &str| serde_json::json!({"name":name, "conclusion":conclusion});
    serde_json::json!({
        "id": id, "name": name, "status": status, "conclusion": conclusion,
        "steps": [step("Set up job", "success"), step(&format!("Run make {failed_step}"), conclusion.unwrap_or("success"))]
    })
}

#[test]
fn the_first_failed_job_ends_the_watch_while_the_other_jobs_still_run() {
    let (world, _) = setup();
    jobs(
        &world,
        "jobs",
        serde_json::json!([
            job(11, "static (checks)", Some("failure"), "preflight-checks"),
            job(12, "static (unit)", None, "preflight-unit"),
            job(13, "e2e (1)", None, "test-e2e"),
        ]),
    );
    world.answer("job-log", &format!(
        "old output\n{}\x1b[31merror: bad build\x1b[0m\x07\n##[error]Process completed with exit code 2.\n{}",
        "build\n".repeat(45), "cleanup\n".repeat(90)
    ));
    let started = std::time::Instant::now();
    let error = watch(&world.root, &world.head(), Duration::from_secs(60), LIMIT)
        .unwrap_err()
        .to_string();
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "the watch waited for the run"
    );
    for expected in [
        "static (checks)",
        "Run make preflight-checks",
        "https://github.com/project/checkout/actions/runs/123",
        "gh run rerun 123 --failed",
        "error: bad build\n##[error]Process completed",
    ] {
        assert!(error.contains(expected), "missing {expected}: {error}");
    }
    for absent in ["e2e (1)", "old output", "cleanup", "\x1b", "\x07"] {
        assert!(!error.contains(absent), "{error}");
    }
    let calls = world.calls();
    assert!(
        calls.contains("api --hostname github.com --allow-escape-sequences repos/project/checkout/actions/jobs/11/logs"),
        "the failed job's log tail was not read: {calls}"
    );
}

#[test]
fn unavailable_job_logs_still_report_the_failure() {
    let (world, _) = setup();
    jobs(
        &world,
        "jobs",
        serde_json::json!([job(11, "browser", Some("failure"), "test-wasm")]),
    );
    let error = watch(&world.root, &world.head(), Duration::ZERO, LIMIT)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("browser (failed step: Run make test-wasm)"),
        "{error}"
    );
    assert!(!error.contains("up to 40 lines"));
}

#[test]
fn a_running_ci_is_watched_until_every_job_passed() {
    let (world, _) = setup();
    jobs(
        &world,
        "jobs-first",
        serde_json::json!([
            job(11, "static (checks)", Some("success"), "preflight-checks"),
            job(12, "static (unit)", None, "preflight-unit"),
        ]),
    );
    jobs(
        &world,
        "jobs",
        serde_json::json!([
            job(11, "static (checks)", Some("success"), "preflight-checks"),
            job(12, "static (unit)", Some("success"), "preflight-unit"),
            job(14, "e2e-evidence", Some("skipped"), "test-e2e"),
        ]),
    );
    watch(&world.root, &world.head(), Duration::ZERO, LIMIT).unwrap();
    assert_eq!(world.calls().matches("/actions/runs/123/jobs").count(), 2);
    assert!(!world.calls().contains("/actions/jobs/"));
}

#[test]
fn a_head_without_a_ci_run_is_waited_for_then_reported() {
    let (world, _) = setup();
    world.answer("runs", r#"{"workflow_runs":[]}"#);
    let error = watch(
        &world.root,
        &world.head(),
        Duration::ZERO,
        Duration::from_millis(50),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("no CI run"), "{error}");
}

#[test]
fn a_run_still_going_at_the_limit_is_reported_with_its_state() {
    let (world, _) = setup();
    jobs(
        &world,
        "jobs",
        serde_json::json!([job(12, "static (unit)", None, "preflight-unit")]),
    );
    let error = watch(
        &world.root,
        &world.head(),
        Duration::ZERO,
        Duration::from_millis(50),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("still running") && error.contains("0 passed, 1 running"),
        "{error}"
    );
}

#[test]
fn jobs_that_passed_do_not_end_the_watch_while_the_run_is_still_going() {
    // Right after `select` ends the list holds only `select`: the static legs and the e2e
    // shards are created later, so "every listed job passed" is not "CI passed".
    let (world, _) = setup();
    world.answer(
        "runs",
        &serde_json::json!({"workflow_runs":[{
            "id":123, "head_sha":world.head(), "status":"in_progress",
            "html_url":"https://github.com/project/checkout/actions/runs/123"
        }]})
        .to_string(),
    );
    jobs(
        &world,
        "jobs",
        serde_json::json!([job(10, "select", Some("success"), "ci-select")]),
    );
    let error = watch(
        &world.root,
        &world.head(),
        Duration::ZERO,
        Duration::from_millis(50),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("still running") && error.contains("1 passed, 0 running"),
        "{error}"
    );
}

#[test]
fn a_busy_lock_after_the_review_exits_75_for_a_rerun() {
    // #1821: the final step found the lock busy; make ship must exit 75 with the busy line,
    // not 1, so a retry loop reruns it and the reviewed PR leaves draft.
    let busy: crate::ship::Result<()> = Err(Box::new(crate::jobs::lock::Busy(
        "`make ship (draft push)` on other in /work/other".into(),
    )));
    let error = crate::ship::postpush::ci::outcome(
        std::path::Path::new("/nonexistent"),
        "abc",
        Some(9),
        busy,
    )
    .unwrap_err();
    assert_eq!(crate::jobs::lock::exit_code(error.as_ref()), 75);
    assert!(error.to_string().starts_with("busy:"), "{error}");
}
