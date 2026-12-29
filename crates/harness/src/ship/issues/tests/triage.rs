use super::super::test_stub::Stub;
use super::*;

fn needs(pairs: &[(&str, &str)]) -> String {
    let map: serde_json::Map<_, _> = pairs
        .iter()
        .map(|(job, result)| {
            (
                (*job).to_owned(),
                serde_json::json!({"result": result, "outputs": {}}),
            )
        })
        .collect();
    serde_json::Value::Object(map).to_string()
}

#[test]
fn failing_jobs_file_one_issue_without_closing_anything() {
    let stub = Stub::new(&serde_json::json!([]));
    triage(
        &stub.root,
        &needs(&[("parser", "failure"), ("ok", "success")]),
        Some("123"),
    )
    .unwrap();
    let calls = stub.calls();
    assert!(calls.contains("<issue>\n<create>"), "{calls}");
    assert!(calls.contains("<Nightly failures of "), "{calls}");
    assert!(!calls.contains("<close>"));
    assert!(!calls.contains("<--jq>"));
    assert!(calls.contains("<--repo>\n<github.com/project/checkout>"));
    assert!(!calls.contains("wrong/override"));
    assert!(stub.bodies().contains("Nightly failures"));
    assert!(stub.bodies().contains("`parser`"));
    assert!(stub.bodies().contains("actions/runs/123"));
}

#[test]
fn triage_requires_the_main_session_and_results() {
    let mut stub = Stub::new(&serde_json::json!([]));
    stub.set("AOE_AGENT_ROLE", "tester");
    stub.set("NIGHTLY_RESULTS", &needs(&[("a", "failure")]));
    assert!(
        execute(&stub.root)
            .unwrap_err()
            .to_string()
            .contains("only to the main session")
    );
    stub.unset("AOE_AGENT_ROLE");
    stub.unset("NIGHTLY_RESULTS");
    assert!(
        execute(&stub.root)
            .unwrap_err()
            .to_string()
            .contains("set NIGHTLY_RESULTS")
    );
    stub.set("NIGHTLY_RESULTS", &needs(&[("a", "skipped")]));
    execute(&stub.root).unwrap();
    assert!(!stub.calls().contains("<issue>"));
}

fn run_jobs() -> String {
    serde_json::json!({"jobs": [
        {"id": 11, "name": "parser", "conclusion": "success",
         "html_url": "https://github.com/project/checkout/actions/runs/123/job/11", "steps": []},
        {"id": 22, "name": "full-functional", "conclusion": "failure",
         "html_url": "https://github.com/project/checkout/actions/runs/123/job/22",
         "steps": [
            {"name": "Run make preflight", "number": 5, "conclusion": "success"},
            {"name": "Run make test-league", "number": 7, "conclusion": "failure"},
            {"name": "Run make test-e2e", "number": 8, "conclusion": "skipped"}
         ]}
    ]})
    .to_string()
}

const JOB_LOG: &str = "\
2026-11-26T11:40:30.1Z PASS [   0.2s] (1/9) crate a::ok\n\
2026-11-26T11:40:31.2Z         FAIL [   0.4s] (2/9) aoe-server map_worker::slow_start\n\
2026-11-26T11:40:32.3Z FAILED ai/tests/test_full_game.py::test_bots_reach_feudal - AssertionError: {'seed': 4}\n\
2026-11-26T11:40:32.4Z FAILED ai/tests/test_full_game.py::test_bots_reach_feudal - AssertionError: {'seed': 4}\n\
2026-11-26T11:40:33.5Z error: python3 exited with Some(1); log: reports/process/python3.log\n\
2026-11-26T11:40:33.6Z ##[error]Process completed with exit code 2.\n";

#[test]
fn a_failing_job_names_its_step_its_failing_tests_and_links_the_log() {
    let mut stub = Stub::new(&serde_json::json!([]));
    stub.set("GH_JOBS_JSON", &run_jobs());
    stub.set("GH_JOB_LOG", JOB_LOG);
    triage(
        &stub.root,
        &needs(&[("parser", "success"), ("full-functional", "failure")]),
        Some("123"),
    )
    .unwrap();
    let calls = stub.calls();
    assert!(
        calls.contains("<repos/project/checkout/actions/runs/123/jobs?per_page=100>"),
        "{calls}"
    );
    assert!(
        calls.contains("<repos/project/checkout/actions/jobs/22/logs>"),
        "{calls}"
    );
    assert!(
        !calls.contains("actions/jobs/11/logs"),
        "only failing jobs have their log read"
    );
    let body = stub.bodies();
    assert!(
        body.contains("- [ ] `full-functional` failed at step `Run make test-league`: https://github.com/project/checkout/actions/runs/123/job/22#step:7:1"),
        "{body}"
    );
    assert!(
        body.contains("`FAIL [   0.4s] (2/9) aoe-server map_worker::slow_start`"),
        "{body}"
    );
    assert!(body.contains("`FAILED ai/tests/test_full_game.py::test_bots_reach_feudal - AssertionError: {'seed': 4}`"), "{body}");
    assert_eq!(
        body.matches("test_bots_reach_feudal").count(),
        1,
        "a repeated line is listed once"
    );
    assert!(
        body.contains("`error: python3 exited with Some(1); log: reports/process/python3.log`"),
        "{body}"
    );
    assert!(
        !body.contains("##[error]") && !body.contains("PASS"),
        "{body}"
    );
}

#[test]
fn failure_lines_are_capped_and_cannot_break_the_markdown() {
    let log: String = (0..40)
        .map(|n| {
            format!(
                "2026-11-26T11:40:30.1Z FAILED test_{n} `x` {}\n",
                "y".repeat(400)
            )
        })
        .collect();
    let lines = failure_lines(&log);
    assert_eq!(lines.len(), FAILURE_LINES);
    for line in lines {
        assert!(
            line.chars().count() <= LINE_CHARS && !line.contains('`'),
            "{line}"
        );
    }
    assert!(failure_lines("nothing wrong here\n").is_empty());
}

#[test]
fn the_failing_reusable_job_keeps_its_step_and_link() {
    let mut stub = Stub::new(&serde_json::json!([]));
    let jobs = run_jobs().replace("full-functional", "prepare-scenes / prepare");
    stub.set("GH_JOBS_JSON", &jobs);
    stub.set("GH_JOB_LOG", JOB_LOG);
    triage(
        &stub.root,
        &needs(&[("prepare-scenes", "failure")]),
        Some("123"),
    )
    .unwrap();
    assert!(stub.bodies().contains("job/22#step:7:1"));
}
