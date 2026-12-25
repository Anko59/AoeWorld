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

#[test]
fn a_range_lists_the_newest_commit_first_and_cannot_break_the_markdown() {
    let raw = serde_json::json!({
        "total_commits": 2,
        "commits": [
            {"sha": "1111111aaaa", "commit": {"message": "old `one`\n\nbody", "author": {"name": "A"}}, "author": {"login": "anko"}},
            {"sha": "2222222bbbb", "commit": {"message": "new\u{7}", "author": {"name": "Bee"}}, "author": null}
        ]
    })
    .to_string();
    let (listed, total) = commits(&raw).unwrap();
    assert_eq!(total, 2);
    assert_eq!(listed[0].sha, "2222222");
    assert_eq!(listed[0].subject, "new");
    assert_eq!(listed[0].author, "Bee");
    assert_eq!(listed[1].subject, "old one");
    assert_eq!(listed[1].author, "anko");
    assert!(commits("not json").is_err());
}

#[test]
fn bodies_carry_the_marker_the_next_run_compares() {
    let latest = &parsed(&[run(42, 142, "schedule", "failure")])[0];
    let green = &parsed(&[run(41, 141, "push", "success")])[0];
    let range = (
        (0..30)
            .map(|n| Commit {
                sha: format!("{n:07}"),
                subject: format!("change {n}"),
                author: "anko".into(),
            })
            .collect::<Vec<_>>(),
        30,
    );
    let body = red_body(
        latest,
        Some(green),
        &range,
        "- [ ] `e2e (3)` failed\n",
        true,
    );
    assert!(body.contains("the daily full run"), "{body}");
    assert!(body.contains("Last green run: [run 141]"), "{body}");
    assert!(
        body.contains("Commits since the last green run (30):"),
        "{body}"
    );
    assert_eq!(body.matches("\n- `0000").count(), COMMIT_LINES);
    assert!(body.contains("and 5 more"), "{body}");
    assert!(body.contains("- [ ] `e2e (3)` failed"), "{body}");
    assert_eq!(written_for(&body), Some((42, "red")));
    let no_green = red_body(latest, None, &(Vec::new(), 0), "- x\n", false);
    assert_eq!(
        written_for(&no_green),
        None,
        "a body without failed jobs is not marked as written"
    );
    assert!(no_green.contains("range below is unknown"), "{no_green}");
    let cleared = green_body(green, Some(latest));
    assert!(cleared.contains("Last red run: [run 142]"), "{cleared}");
    assert_eq!(written_for(&cleared), Some((41, "green")));
    assert_eq!(written_for("no marker"), None);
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
fn a_red_dev_rewrites_the_tracking_issue_in_place_and_never_comments() {
    let stub = red_stub();
    execute(&stub.root).unwrap();
    let calls = stub.calls();
    assert!(calls.contains("<issue>\n<edit>\n<1141>"), "{calls}");
    assert!(
        calls.contains(&format!("/compare/{:040x}...{:040x}?per_page=", 141, 142)),
        "{calls}"
    );
    assert!(
        !calls.contains("<comment>") && !calls.contains("<create>") && !calls.contains("<reopen>"),
        "{calls}"
    );
    assert!(calls.contains("<--title>\n<CI on dev: red>"), "{calls}");
    assert!(
        calls.contains("<--repo>\n<github.com/project/checkout>"),
        "{calls}"
    );
    let body = stub.bodies();
    assert!(
        body.contains("`native-coverage` failed at step `Run make coverage`"),
        "{body}"
    );
    assert!(
        body.contains("`FAIL [   3.7s] (3550/5492) aoe-server combat::thousand`"),
        "{body}"
    );
    assert!(
        !body.contains("`required`"),
        "the aggregate job is left out when another job failed: {body}"
    );
    assert!(
        body.contains("`abcdef0` routes: slice every tick (anko)"),
        "{body}"
    );
    assert!(body.contains("<!-- aoe-dev-ci: 42 red -->"), "{body}");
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
fn a_green_dev_says_so_and_the_job_needs_the_main_session() {
    let mut stub = red_stub();
    stub.set("GH_JOBS_JSON", &jobs_failing("e2e"));
    stub.set(
        "GH_RUNS_JSON",
        &runs(&[
            run(44, 144, "push", "success"),
            run(42, 142, "schedule", "failure"),
        ]),
    );
    execute(&stub.root).unwrap();
    let calls = stub.calls();
    assert!(calls.contains("<CI on dev: green>"), "{calls}");
    assert!(!calls.contains("/compare/"), "{calls}");
    assert!(stub.bodies().contains("<!-- aoe-dev-ci: 44 green -->"));
    stub.set("AOE_AGENT_ROLE", "tester");
    assert!(
        execute(&stub.root)
            .unwrap_err()
            .to_string()
            .contains("only to the main session")
    );
}

#[test]
fn the_route_make_target_and_workflow_reach_the_status() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
    assert!(
        read(".agents/hooks/harness.sh")
            .contains("dev-ci-status) probe=crates/harness/src/ship/issues/dev_ci.rs")
    );
    assert!(
        read("make/ship.mk")
            .contains("dev-ci-status:\n\t@.agents/hooks/harness.sh exec dev-ci-status")
    );
    let job = read(".github/workflows/dev-status.yml");
    for line in [
        "workflows: [AoeWorld validation, AoeWorld dev checks]",
        "types: [completed]",
        "group: dev-ci-status\n      cancel-in-progress: false",
        "ref: dev",
        "github.event.workflow_run.head_branch == 'dev'",
        "github.event.workflow_run.event == 'push'",
        "github.event.workflow_run.event == 'schedule'",
        "issues: write",
        "run: make dev-ci-status",
        "GH_TOKEN: ${{ github.token }}",
    ] {
        assert!(job.contains(line), "{line}");
    }
}

fn page(first: u32, last: u32, total: u32) -> String {
    let commits: Vec<_> = (first..=last)
        .map(|n| {
            serde_json::json!({
                "sha": format!("{n:07}aaaa"),
                "commit": {"message": format!("change {n}"), "author": {"name": "A"}},
                "author": {"login": "anko"}
            })
        })
        .collect();
    serde_json::json!({"total_commits": total, "commits": commits}).to_string()
}

#[test]
fn a_long_range_lists_its_newest_commits_not_the_first_page() {
    // 230 commits since the last green run: the compare API lists them oldest first, 100 a page.
    let mut stub = red_stub();
    stub.set("GH_COMPARE_FIRST", &page(1, 1, 230));
    stub.set("GH_COMPARE_P3", &page(201, 230, 230));
    execute(&stub.root).unwrap();
    let body = stub.bodies();
    assert!(
        body.contains("Commits since the last green run (230):"),
        "{body}"
    );
    assert!(body.contains("- `0000230` change 230"), "{body}");
    assert!(body.contains("- `0000206` change 206"), "{body}");
    assert!(!body.contains("change 205"), "{body}");
    assert!(body.contains("- and 205 more"), "{body}");
    let calls = stub.calls();
    assert!(
        calls.contains("per_page=100&page=3") && !calls.contains("per_page=100&page=1"),
        "{calls}"
    );
}

#[test]
fn a_last_page_shorter_than_the_list_is_completed_from_the_page_before() {
    let mut stub = red_stub();
    stub.set("GH_COMPARE_FIRST", &page(1, 1, 105));
    stub.set("GH_COMPARE_P2", &page(101, 105, 105));
    stub.set("GH_COMPARE_P1", &page(1, 100, 105));
    execute(&stub.root).unwrap();
    let body = stub.bodies();
    assert!(body.contains("- `0000105` change 105"), "{body}");
    assert!(body.contains("- `0000081` change 81"), "{body}");
    assert!(!body.contains("change 80"), "{body}");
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

#[test]
fn a_red_run_that_lists_no_failed_job_is_written_without_its_marker() {
    let mut stub = red_stub();
    stub.set("GH_JOBS_JSON", &serde_json::json!({"jobs": []}).to_string());
    execute(&stub.root).unwrap();
    let body = stub.bodies();
    assert!(body.contains("GitHub lists no failed job (yet)"), "{body}");
    assert!(!body.contains("aoe-dev-ci:"), "{body}");
    // A second job for the same run writes it again, now that nothing marks it as done.
    execute(&stub.root).unwrap();
    assert_eq!(stub.calls().matches("<edit>").count(), 2);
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

#[test]
fn a_green_push_clears_a_daily_run_that_failed_in_a_job_the_push_runs() {
    let stub = daily_red_then_green_push("e2e");
    execute(&stub.root).unwrap();
    assert!(
        stub.calls().contains("<CI on dev: green>"),
        "{}",
        stub.calls()
    );
    assert!(stub.bodies().contains("<!-- aoe-dev-ci: 44 green -->"));
}

#[test]
fn a_green_daily_run_clears_it_and_a_skipped_job_never_reads_as_red() {
    let mut stub = daily_red_then_green_push("native-coverage");
    stub.set(
        "GH_RUNS_JSON",
        &runs(&[
            run(46, 146, "push", "success"),
            run(45, 145, "schedule", "success"),
            run(42, 142, "schedule", "failure"),
        ]),
    );
    execute(&stub.root).unwrap();
    let calls = stub.calls();
    assert!(calls.contains("<CI on dev: green>"), "{calls}");
    assert!(
        !calls.contains("/jobs"),
        "no jobs are read for a clean run: {calls}"
    );
    // A push whose run ended in success is green whatever its jobs skipped: only the conclusion counts.
    let skipped = parsed(&[run(50, 150, "push", "success")]);
    assert!(matches!(status(&skipped), Some(Status::Green { .. })));
}
