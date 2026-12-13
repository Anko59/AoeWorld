//! `make ship-watch`: an agent learns of the first failed CI job when it fails, not when the
//! whole run ends (the `static (checks)` leg fails minutes before the e2e shards finish).
use super::ci_alongside::setup;
use crate::ship::postpush::ci::watch;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(30);

fn jobs(world: &super::stub::World, name: &str, list: serde_json::Value) {
    world.answer(name, &serde_json::json!([{ "jobs": list }]).to_string());
}

fn job(
    id: u64,
    name: &str,
    status: &str,
    conclusion: Option<&str>,
    failed_step: &str,
) -> serde_json::Value {
    let step =
        |name: &str, conclusion: &str| serde_json::json!({"name":name, "conclusion":conclusion});
    serde_json::json!({
        "id": id, "name": name, "status": status, "conclusion": conclusion,
        "steps": [step("Set up job", "success"), step(failed_step, conclusion.unwrap_or("success"))]
    })
}

#[test]
fn the_first_failed_job_ends_the_watch_while_the_other_jobs_still_run() {
    let (world, _) = setup();
    jobs(
        &world,
        "jobs",
        serde_json::json!([
            job(
                11,
                "static (checks)",
                "completed",
                Some("failure"),
                "Run make preflight-checks"
            ),
            job(
                12,
                "static (unit)",
                "in_progress",
                None,
                "Run make preflight-unit"
            ),
            job(13, "e2e (1)", "in_progress", None, "Run make test-e2e"),
        ]),
    );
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
    ] {
        assert!(error.contains(expected), "missing {expected}: {error}");
    }
    assert!(!error.contains("e2e (1)"), "{error}");
    let calls = world.calls();
    assert!(
        calls.contains("run view 123 --job 11 --log-failed"),
        "the failed job's log tail was not read: {calls}"
    );
}

#[test]
fn a_running_ci_is_watched_until_every_job_passed() {
    let (world, _) = setup();
    jobs(
        &world,
        "jobs-first",
        serde_json::json!([
            job(
                11,
                "static (checks)",
                "completed",
                Some("success"),
                "Run make preflight-checks"
            ),
            job(
                12,
                "static (unit)",
                "in_progress",
                None,
                "Run make preflight-unit"
            ),
        ]),
    );
    jobs(
        &world,
        "jobs",
        serde_json::json!([
            job(
                11,
                "static (checks)",
                "completed",
                Some("success"),
                "Run make preflight-checks"
            ),
            job(
                12,
                "static (unit)",
                "completed",
                Some("success"),
                "Run make preflight-unit"
            ),
            job(
                14,
                "e2e-evidence",
                "completed",
                Some("skipped"),
                "Run make test-e2e"
            ),
        ]),
    );
    watch(&world.root, &world.head(), Duration::ZERO, LIMIT).unwrap();
    assert_eq!(world.calls().matches("/actions/runs/123/jobs").count(), 2);
    assert!(!world.calls().contains("--log-failed"));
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
        serde_json::json!([job(
            12,
            "static (unit)",
            "in_progress",
            None,
            "Run make preflight-unit"
        )]),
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
        serde_json::json!([job(
            10,
            "select",
            "completed",
            Some("success"),
            "Run select"
        )]),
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
