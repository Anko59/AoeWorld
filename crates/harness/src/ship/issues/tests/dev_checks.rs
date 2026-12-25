use super::super::{dev_ci::execute, test_stub::Stub};
use super::*;

fn run(number: u64, conclusion: Option<&str>) -> serde_json::Value {
    serde_json::json!({
        "id": number + 1000, "run_number": number, "event": "push", "conclusion": conclusion,
        "head_sha": format!("{number:040x}"), "created_at": "2026-12-25T06:13:09Z",
        "display_title": format!("Merge `{number}`"),
        "html_url": format!("https://github.com/project/checkout/actions/runs/{}", number + 1000)
    })
}

fn listing(items: &[serde_json::Value]) -> String {
    serde_json::json!({ "workflow_runs": items }).to_string()
}

fn parsed(items: &[serde_json::Value]) -> Vec<Run> {
    serde_json::from_str::<Runs>(&listing(items))
        .unwrap()
        .workflow_runs
}

const RED: Option<&str> = Some("failure");
const GREEN: Option<&str> = Some("success");

#[test]
fn the_merge_that_broke_dev_is_the_first_red_one_after_a_green_one() {
    // Out of order: a merge's run may end after that of a later merge.
    let runs = parsed(&[
        run(3, RED),
        run(5, None),
        run(1, RED),
        run(4, RED),
        run(2, GREEN),
    ]);
    match checks(&runs) {
        Checks::Red {
            latest,
            first,
            green,
            silent,
        } => {
            assert_eq!((latest.run_number, first.run_number), (4, 3));
            assert_eq!((green.unwrap().run_number, silent), (2, 0));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        checks(&parsed(&[run(6, GREEN), run(5, RED)])),
        Checks::Green(run) if run.run_number == 6
    ));
    assert_eq!(checks(&[]), Checks::Unknown);
    assert_eq!(checks(&parsed(&[run(1, None)])), Checks::Unknown);
    assert!(checks(&parsed(&[run(1, Some("timed_out"))])).is_red());
}

#[test]
fn a_merge_without_a_result_is_not_passed_over_in_silence() {
    let runs = parsed(&[
        run(4, RED),
        run(3, None),
        run(2, Some("cancelled")),
        run(1, GREEN),
    ]);
    let state = checks(&runs);
    assert!(matches!(state, Checks::Red { silent: 2, .. }), "{state:?}");
    let text = state.red_text("- x\n");
    assert!(
        text.contains("2 merge(s) between the two have no result"),
        "{text}"
    );
    let runs = parsed(&[run(4, RED)]);
    let text = checks(&runs).red_text("- x\n");
    assert!(text.contains("an older merge may be the cause"), "{text}");
}

/// A green full run, and the static checks of the merges `checks`.
fn stub(checks: &[serde_json::Value]) -> Stub {
    let mut stub = Stub::new(&serde_json::json!([]));
    stub.set("GH_RUNS_JSON", &listing(&[run(41, GREEN)]));
    stub.set("GH_CHECKS_JSON", &listing(checks));
    stub.set(
        "GH_JOBS_JSON",
        &serde_json::json!({"jobs": [
            {"id": 22, "name": "static-checks", "conclusion": "failure",
             "html_url": "https://github.com/project/checkout/actions/runs/1008/job/22",
             "steps": [{"name": "Run make preflight-checks", "number": 5, "conclusion": "failure"}]}
        ]})
        .to_string(),
    );
    stub.set(
        "GH_JOB_LOG",
        "2026-12-25T06:20:01Z   FAIL structure-check 0.9s\n",
    );
    stub.set("GH_VIEW_BODY", "Nothing written yet.");
    stub
}

/// The issue as the last write left it.
fn keep(stub: &mut Stub, state: &str) {
    let written = stub.bodies();
    let body = written.split("\n===\n").filter(|b| !b.is_empty()).last();
    stub.set(
        "GH_VIEW_JSON",
        &serde_json::json!({"state": state, "body": body.unwrap()}).to_string(),
    );
}

fn edits(stub: &Stub) -> usize {
    stub.calls().matches("<edit>").count()
}

#[test]
fn red_static_checks_turn_the_issue_red_whatever_the_full_run_said() {
    let mut stub = stub(&[run(8, RED), run(7, RED), run(6, GREEN)]);
    execute(&stub.root).unwrap();
    let (calls, body) = (stub.calls(), stub.bodies());
    assert!(calls.contains("<CI on dev: red>"), "{calls}");
    assert!(
        body.contains("Red since the merge **Merge 7**: [run 7]"),
        "{body}"
    );
    assert!(body.contains("Last green merge: [run 6]"), "{body}");
    assert!(
        body.contains("`static-checks` failed at step `Run make preflight-checks`"),
        "{body}"
    );
    assert!(
        body.contains("The latest run of `ci.yml` is green"),
        "{body}"
    );

    // The same state is written once; a closed issue reopens; a green merge clears it.
    keep(&mut stub, "OPEN");
    execute(&stub.root).unwrap();
    assert_eq!(edits(&stub), 1);
    keep(&mut stub, "CLOSED");
    execute(&stub.root).unwrap();
    assert_eq!(edits(&stub), 2);
    assert!(stub.calls().contains("<issue>\n<reopen>\n<1141>"));
    stub.set("GH_CHECKS_JSON", &listing(&[run(9, GREEN), run(8, RED)]));
    execute(&stub.root).unwrap();
    assert!(
        stub.calls().contains("<CI on dev: green>"),
        "{}",
        stub.calls()
    );

    // The next green merge changes nothing worth an edit.
    keep(&mut stub, "OPEN");
    stub.set("GH_CHECKS_JSON", &listing(&[run(10, GREEN), run(9, GREEN)]));
    execute(&stub.root).unwrap();
    assert_eq!(edits(&stub), 3);
}

#[test]
fn green_static_checks_do_not_clear_a_red_full_run() {
    let mut stub = stub(&[run(8, GREEN)]);
    stub.set("GH_RUNS_JSON", &listing(&[run(41, RED)]));
    execute(&stub.root).unwrap();
    assert!(
        stub.calls().contains("<CI on dev: red>"),
        "{}",
        stub.calls()
    );
    assert!(stub.bodies().contains("Static checks of each merge: green"));
}

#[test]
fn every_merge_to_dev_has_its_own_run_that_nothing_cancels_or_waits_for() {
    let read = |path: &str| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        std::fs::read_to_string(root.join(path)).unwrap()
    };
    let workflow = read(".github/workflows/dev-checks.yml");
    for line in [
        "name: AoeWorld dev checks\n",
        "on:\n  push:\n    branches: [dev]\n",
        "permissions:\n  contents: read\n",
        "group: dev-checks-${{ github.sha }}\n  cancel-in-progress: false\n",
        "run: make preflight-checks\n",
    ] {
        assert!(workflow.contains(line), "{line}");
    }
    for word in ["pull_request", "write", "secret", "continue-on-error"] {
        assert!(!workflow.contains(word), "{word}");
    }
    // The same command as the leg of a push run, which stays.
    let validation = read(".github/workflows/ci.yml");
    assert!(validation.contains("run: make preflight-${{ matrix.part }}"));
    let status = read(".github/workflows/dev-status.yml");
    assert!(status.contains("workflows: [AoeWorld validation, AoeWorld dev checks]"));
}
