use super::super::test_stub::Stub;
use super::*;

fn run(id: u64, number: u64, event: &str, conclusion: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "run_number": number, "event": event, "conclusion": conclusion,
        "head_sha": format!("{number:040x}"), "created_at": "2026-11-27T04:13:09Z",
        "html_url": format!("https://github.com/project/checkout/actions/runs/{id}")
    })
}

fn runs(items: &[serde_json::Value]) -> String {
    serde_json::json!({ "workflow_runs": items }).to_string()
}

fn parsed(items: &[serde_json::Value]) -> Vec<Run> {
    serde_json::from_str::<Runs>(&runs(items))
        .unwrap()
        .workflow_runs
}

#[test]
fn the_latest_push_or_scheduled_run_decides_and_nothing_else_counts() {
    let all = parsed(&[
        run(5, 105, "pull_request", "failure"),
        run(4, 104, "workflow_dispatch", "failure"),
        run(3, 103, "push", "cancelled"),
        run(2, 102, "schedule", "failure"),
        run(1, 101, "push", "success"),
        run(0, 100, "push", "failure"),
    ]);
    match status(&all).unwrap() {
        Status::Red { latest, green } => {
            assert_eq!(latest.id, 2, "the scheduled run is the latest that counts");
            assert_eq!(green.unwrap().id, 1);
        }
        other => panic!("{other:?}"),
    }
    // Order of the listing does not matter: the run number does.
    let mut shuffled = all;
    shuffled.reverse();
    assert!(matches!(status(&shuffled), Some(Status::Red { .. })));
    let green = parsed(&[
        run(8, 108, "push", "success"),
        run(7, 107, "push", "failure"),
    ]);
    match status(&green).unwrap() {
        Status::Green { latest, red } => {
            assert_eq!((latest.id, red.unwrap().id), (8, 7));
        }
        other => panic!("{other:?}"),
    }
    assert!(status(&parsed(&[run(9, 109, "pull_request", "failure")])).is_none());
    assert!(status(&[]).is_none());
}

fn jobs() -> String {
    jobs_failing("native-coverage")
}

fn jobs_failing(job: &str) -> String {
    serde_json::json!({"jobs": [
        {"id": 11, "name": "static (unit)", "conclusion": "success",
         "html_url": "https://github.com/project/checkout/actions/runs/42/job/11", "steps": []},
        {"id": 22, "name": job, "conclusion": "failure",
         "html_url": "https://github.com/project/checkout/actions/runs/42/job/22",
         "steps": [{"name": "Run make coverage", "number": 6, "conclusion": "failure"}]},
        {"id": 33, "name": "required", "conclusion": "failure",
         "html_url": "https://github.com/project/checkout/actions/runs/42/job/33",
         "steps": [{"name": "Validate", "number": 5, "conclusion": "failure"}]}
    ]})
    .to_string()
}

const COMPARE: &str = r#"{"total_commits":1,"commits":[{"sha":"abcdef0123","commit":{"message":"routes: slice every tick","author":{"name":"A"}},"author":{"login":"anko"}}]}"#;

fn red_stub() -> Stub {
    let mut stub = Stub::new(&serde_json::json!([]));
    stub.set(
        "GH_RUNS_JSON",
        &runs(&[
            run(42, 142, "schedule", "failure"),
            run(41, 141, "push", "success"),
        ]),
    );
    stub.set("GH_COMPARE_JSON", COMPARE);
    stub.set("GH_JOBS_JSON", &jobs());
    stub.set(
        "GH_JOB_LOG",
        "2026-11-27T04:20:01Z         FAIL [   3.7s] (3550/5492) aoe-server combat::thousand\n",
    );
    stub.set("GH_VIEW_BODY", "No run has written it yet.");
    stub
}

#[test]
fn the_same_state_is_not_written_twice_and_a_closed_issue_reopens_when_red() {
    let mut stub = red_stub();
    stub.set(
        "GH_VIEW_JSON",
        &serde_json::json!({"state": "OPEN", "body": "<!-- aoe-dev-checks: none -->\n<!-- aoe-dev-ci: 42 red -->\n"})
            .to_string(),
    );
    execute(&stub.root).unwrap();
    assert!(!stub.calls().contains("<edit>"), "{}", stub.calls());
    stub.set(
        "GH_VIEW_JSON",
        &serde_json::json!({"state": "CLOSED", "body": "<!-- aoe-dev-checks: none -->\n<!-- aoe-dev-ci: 42 red -->\n"})
            .to_string(),
    );
    execute(&stub.root).unwrap();
    let calls = stub.calls();
    assert!(
        calls.contains("<edit>") && calls.contains("<issue>\n<reopen>\n<1141>"),
        "{calls}"
    );
}

#[test]
fn jobs_github_cannot_give_fail_the_job_and_write_nothing() {
    let mut stub = red_stub();
    stub.set(
        "GH_FAIL",
        "repos/project/checkout/actions/runs/42/jobs?per_page=100",
    );
    assert!(execute(&stub.root).is_err());
    assert!(!stub.calls().contains("<edit>"), "{}", stub.calls());
}

/// A push to dev leaves `native-coverage`, `qualification` and `exhaustive` out (docs/ci-selection.md):
/// a green push is not a green dev for a daily run that failed in one of them, and it is for any other job.
fn daily_red_then_green_push(failing: &str) -> Stub {
    let mut stub = red_stub();
    stub.set(
        "GH_RUNS_JSON",
        &runs(&[
            run(44, 144, "push", "success"),
            run(43, 143, "push", "success"),
            run(42, 142, "schedule", "failure"),
            run(41, 141, "push", "success"),
        ]),
    );
    stub.set("GH_JOBS_JSON", &jobs_failing(failing));
    stub
}

#[test]
fn a_green_push_does_not_clear_a_daily_run_that_failed_in_a_job_the_push_skips() {
    for job in ["native-coverage", "qualification", "exhaustive"] {
        let stub = daily_red_then_green_push(job);
        execute(&stub.root).unwrap();
        let calls = stub.calls();
        assert!(calls.contains("<CI on dev: red>"), "{job}: {calls}");
        assert!(!calls.contains("<CI on dev: green>"), "{job}: {calls}");
        let body = stub.bodies();
        assert!(
            body.contains("<!-- aoe-dev-ci: 42 red -->"),
            "{job}: {body}"
        );
        assert!(body.contains(&format!("`{job}` failed")), "{job}: {body}");
        // The range runs from the last green run before the daily run, not from the push.
        assert!(
            calls.contains(&format!("/compare/{:040x}...{:040x}?per_page=", 141, 142)),
            "{job}: {calls}"
        );
    }
}
