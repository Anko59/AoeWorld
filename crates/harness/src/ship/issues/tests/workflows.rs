use super::super::{marked_body, test_stub::Stub};
use super::*;
use serde_json::json;

#[test]
fn the_last_five_completed_runs_must_all_be_failures() {
    let mut runs: Vec<_> = [
        "failure",
        "startup_failure",
        "timed_out",
        "failure",
        "failure",
    ]
    .into_iter()
    .map(|value| Run {
        id: 1,
        conclusion: Some(value.into()),
    })
    .collect();
    assert!(failed(&runs));
    assert!(!failed(&runs[..4]));
    for other in [
        Some("success"),
        Some("cancelled"),
        Some("skipped"),
        Some("neutral"),
        None,
    ] {
        runs[2].conclusion = other.map(str::to_owned);
        assert!(!failed(&runs));
    }
}

#[test]
fn a_green_night_reports_an_outage_without_jobs_once_and_survives_an_unreadable_workflow() {
    let title = "Workflow failing repeatedly: .github/workflows/post-push.yml (42)";
    for open in [false, true] {
        let listing = if open {
            json!([{"number":7, "title":title, "body":marked_body("existing",title).unwrap(),
                "labels":[{"name":"agent-found"}]}])
        } else {
            json!([])
        };
        let mut stub = Stub::new(&listing);
        stub.set("NIGHTLY_RESULTS", r#"{"parser":{"result":"success"}}"#);
        stub.set(
            "GH_WORKFLOWS",
            &json!({"total_count":3,"workflows":[
                {"id":40,"state":"disabled_manually","path":"disabled.yml"},
                {"id":41,"state":"active","path":"broken.yml"},
                {"id":42,"state":"active","path":".github/workflows/post-push.yml"}
            ]})
            .to_string(),
        );
        stub.set(
            "GH_FAIL",
            "repos/project/checkout/actions/workflows/41/runs?status=completed&per_page=5",
        );
        let runs: Vec<_> = (1..=5)
            .map(|id| json!({"id":id,"conclusion":"startup_failure"}))
            .collect();
        stub.set("GH_RUNS_JSON", &json!({"workflow_runs":runs}).to_string());
        triage::execute(&stub.root).unwrap();
        let calls = stub.calls();
        assert!(!calls.contains("workflows/40/"));
        assert!(calls.contains("workflows/41/") && calls.contains("workflows/42/"));
        assert!(!calls.contains("<comment>") && !calls.contains("/jobs"));
        assert_eq!(
            calls.matches("<issue>\n<create>").count(),
            usize::from(!open),
            "{calls}"
        );
        if !open {
            assert!(calls.contains(title));
            assert_eq!(stub.bodies().matches("startup_failure").count(), 5);
            assert!(
                stub.bodies()
                    .contains("https://github.com/project/checkout/actions/runs/5")
            );
        }
    }
}

#[test]
fn the_next_night_repairs_a_report_after_creation_without_commenting() {
    let mut stub = Stub::new(&json!([]));
    stub.set("NIGHTLY_RESULTS", r#"{"parser":{"result":"success"}}"#);
    stub.set(
        "GH_WORKFLOWS",
        r#"{"total_count":1,"workflows":[{"id":42,"state":"active","path":"broken.yml"}]}"#,
    );
    let runs: Vec<_> = (1..=5)
        .map(|id| json!({"id":id,"conclusion":"failure"}))
        .collect();
    stub.set("GH_RUNS_JSON", &json!({"workflow_runs":runs}).to_string());
    stub.set("GH_TRACE_PLACEMENT", "1");
    stub.set("GH_FAIL_TYPE", "1");
    triage::execute(&stub.root).unwrap();
    let first = stub.calls();
    assert!(first.contains("<issue>\n<create>"));
    assert!(first.contains("updateIssueIssueType"));
    assert!(!first.contains("setIssueFieldValue"));

    stub.unset("GH_FAIL_TYPE");
    stub.set(
        "GH_LIST_JSON",
        &json!([{"number":99,
        "title":"Workflow failing repeatedly: broken.yml (42)",
        "body":stub.bodies().split("\n===\n").next().unwrap(),
        "labels":[{"name":"agent-found"}]}])
        .to_string(),
    );
    triage::execute(&stub.root).unwrap();
    let second = stub.calls();
    let repair = &second[first.len()..];
    let goal = Config::load(&stub.root).unwrap().goal("ci").unwrap();
    assert!(repair.contains(r#""number":99"#));
    assert!(repair.contains(&format!(r#""parent":{goal}"#)));
    for mutation in ["updateIssueIssueType", "setIssueFieldValue", "addSubIssue"] {
        assert!(repair.contains(mutation), "{repair}");
    }

    stub.set(
        "GH_PLACED",
        &json!({"data":{"repository":{"issue":{
            "id":"I","status":{"name":"Todo"},"issueType":{"name":"Task"},
            "parent":{"number":goal},"issueFieldValues":{"nodes":[
                {"field":{"name":"Area"},"name":"ci"},
                {"field":{"name":"Source"},"name":"nightly"},
                {"field":{"name":"Priority"},"name":"P2"}
            ]}
        }}}})
        .to_string(),
    );
    triage::execute(&stub.root).unwrap();
    let calls = stub.calls();
    assert!(!calls[second.len()..].contains("mutation"));
    assert_eq!(calls.matches("<issue>\n<create>").count(), 1);
    assert!(!calls.contains("<comment>"));
}
