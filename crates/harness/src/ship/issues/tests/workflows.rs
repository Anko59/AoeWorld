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
