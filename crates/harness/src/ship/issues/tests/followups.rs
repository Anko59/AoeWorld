use super::super::test_stub::Stub;
use super::*;
use crate::review::protocol::Reported;

fn report(findings: Vec<Finding>) -> Report {
    Report {
        version: 1,
        head: "0123456789abcdef0123456789abcdef01234567".into(),
        branch: "feature".into(),
        base: String::new(),
        merge_base: String::new(),
        tier: "low".into(),
        floor: "low".into(),
        runtime: "claude".into(),
        runtime_fallback: false,
        model: "scripted".into(),
        effort: "medium".into(),
        personas: vec!["quick".into()],
        rounds: 1,
        findings,
        written_grade: 9,
        grade: 9,
        summary: "scripted".into(),
        failures: vec![],
        merge_grade: 8,
        started: 0,
        finished: 0,
        closing: false,
        change_fingerprint: None,
        policy_fingerprint: None,
        reused_from: None,
        increment: None,
        task_fingerprint: None,
        note: None,
        decision: None,
        base_branch: "dev".into(),
    }
}

#[test]
fn reviewer_text_is_safe_and_findings_keep_severity_and_location() {
    let finding = Finding {
        id: "one".into(),
        reporter: 0,
        round: 1,
        reported: Reported {
            file: "crates/simulation/a.rs".into(),
            line: Some(12),
            severity: Severity::Major,
            category: "correctness".into(),
            claim: "bad\n<!-- injection\u{202e}".into(),
            trigger: String::new(),
            expected_vs_actual: String::new(),
            evidence: String::new(),
        },
        votes: vec![],
        status: Status::Disputed,
        members: vec![],
    };
    let line = item(&finding);
    assert!(line.contains("crates/simulation/a.rs:12"));
    assert!(line.contains("major, disputed"));
    assert!(!line.contains("<!--"));
    assert!(!line.contains("bad\n"));
    assert!(!line.contains('\u{202e}'));
    assert_eq!(pr_number("https://github.com/a/b/pull/42"), Some(42));
    assert_eq!(pr_number("https://github.com/a/b/issues/42"), None);
}

#[test]
fn ship_files_findings_as_one_task_per_side() {
    let stub = Stub::new(&serde_json::json!([]));
    let finding = |path: &str, status| Finding {
        id: path.into(),
        reporter: 0,
        round: 1,
        reported: Reported {
            file: path.into(),
            line: Some(4),
            severity: Severity::Major,
            category: "correctness".into(),
            claim: "broken".into(),
            trigger: String::new(),
            expected_vs_actual: String::new(),
            evidence: String::new(),
        },
        votes: vec![],
        status,
        members: vec![],
    };
    let review = report(vec![
        finding("crates/server/src/lib.rs", Status::Confirmed),
        finding("docs/issues.md", Status::Disputed),
        finding("crates/client/src/lib.rs", Status::Refuted),
    ]);
    file(
        &stub.root,
        "https://github.com/project/checkout/pull/42",
        &review,
    )
    .unwrap();
    let calls = stub.calls();
    assert!(
        calls.contains("<Review findings of PR #42 (game code)>"),
        "{calls}"
    );
    assert!(
        calls.contains("<Review findings of PR #42 (tooling)>"),
        "{calls}"
    );
    assert_eq!(calls.matches("<issue>\n<create>").count(), 2, "{calls}");
    assert!(!calls.contains("<close>"));
    assert!(!calls.contains("<--jq>"));
    assert!(calls.contains("<--repo>\n<github.com/project/checkout>"));
    assert!(!calls.contains("wrong/override"));
    let bodies = stub.bodies();
    let (game, other) = bodies.split_once("===").unwrap();
    assert!(game.contains("crates/server/src/lib.rs"));
    assert!(!game.contains("docs/issues.md"));
    assert!(other.contains("docs/issues.md"));
    assert!(!bodies.contains("crates/client/src/lib.rs"));
}

#[test]
fn matching_findings_keep_the_highest_severity_and_untrusted_details_are_sanitised() {
    let stub = Stub::new(&serde_json::json!([]));
    let finding = |severity, claim: &str| Finding {
        id: format!("{severity:?}"),
        reporter: 0,
        round: 1,
        reported: Reported {
            file: "crates/server/a.rs".into(),
            line: Some(8),
            severity,
            category: "correctness".into(),
            claim: claim.into(),
            trigger: "<tag>\ntrigger".into(),
            expected_vs_actual: "expected".into(),
            evidence: "proof".into(),
        },
        votes: vec![],
        status: Status::Confirmed,
        members: vec![],
    };
    let review = report(vec![
        finding(Severity::Minor, "Broken!"),
        finding(Severity::Critical, "broken"),
    ]);
    file(
        &stub.root,
        "https://github.com/project/checkout/pull/42",
        &review,
    )
    .unwrap();
    let body = stub.bodies();
    assert_eq!(body.matches("crates/server/a.rs:8").count(), 1);
    assert!(body.contains("critical, confirmed"));
    assert!(body.contains("&lt;tag> trigger"));
    assert!(body.contains("Expected vs actual: expected"));
    assert!(body.contains("Evidence: proof"));
}

#[test]
fn bodies_are_bounded_and_the_other_side_is_filed_after_a_failure() {
    let mut stub = Stub::new(&serde_json::json!([]));
    stub.set("GH_FAIL", "Review findings of PR #42 (game code)");
    let finding = |i: usize, path: &str| Finding {
        id: i.to_string(),
        reporter: 0,
        round: 1,
        reported: Reported {
            file: path.into(),
            line: Some(i as u32),
            severity: Severity::Minor,
            category: "c".repeat(2000),
            claim: format!("claim {i} {}", "x".repeat(2000)),
            trigger: "t".repeat(2000),
            expected_vs_actual: "e".repeat(2000),
            evidence: "z".repeat(2000),
        },
        votes: vec![],
        status: Status::Confirmed,
        members: vec![],
    };
    let mut findings = vec![finding(0, "crates/server/a.rs")];
    findings.extend((1..100).map(|i| finding(i, "docs/a.md")));
    file(
        &stub.root,
        "https://github.com/project/checkout/pull/42",
        &report(findings),
    )
    .unwrap();
    let calls = stub.calls();
    assert!(
        calls.contains("<Review findings of PR #42 (tooling)>"),
        "{calls}"
    );
    assert!(!calls.contains("<edit>"));
    let body = stub.bodies();
    assert!(body.chars().count() <= 50_000);
    assert!(body.contains("more findings, see https://github.com/project/checkout/pull/42"));
    assert!(!body.contains(&"t".repeat(601)));
}

#[test]
fn a_second_ship_of_the_same_pull_request_comments_its_findings_on_the_open_task() {
    let title = "Review findings of PR #42 (tooling)";
    let marker = format!(
        "earlier findings\n\n<!-- aoe-fingerprint: {} -->",
        fingerprint(title)
    );
    let stub = Stub::new(&serde_json::json!([{
        "number": 7,
        "title": title,
        "body": marker,
        "labels": [{"name": "agent-found"}],
        "createdAt": "2026-01-01T00:00:00Z",
        "url": "https://api.github.com/repos/project/checkout/issues/7",
        "html_url": "https://github.com/project/checkout/issues/7"
    }]));
    let finding = Finding {
        id: "one".into(),
        reporter: 0,
        round: 1,
        reported: Reported {
            file: "docs/a.md".into(),
            line: Some(3),
            severity: Severity::Minor,
            category: "docs".into(),
            claim: "second round finding".into(),
            trigger: String::new(),
            expected_vs_actual: String::new(),
            evidence: String::new(),
        },
        votes: vec![],
        status: Status::Confirmed,
        members: vec![],
    };
    file(
        &stub.root,
        "https://github.com/project/checkout/pull/42",
        &report(vec![finding]),
    )
    .unwrap();
    let calls = stub.calls();
    assert!(calls.contains("<issue>\n<comment>\n<7>"), "{calls}");
    assert!(!calls.contains("<issue>\n<create>"), "{calls}");
    assert!(stub.bodies().contains("second round finding"));
}

#[test]
fn advisories_are_one_pr_comment_and_only_serious_findings_open_a_task() {
    let stub = Stub::new(&serde_json::json!([]));
    let finding = |severity, claim: &str| Finding {
        id: claim.into(),
        reporter: 0,
        round: 1,
        reported: Reported {
            file: "crates/server/a.rs".into(),
            line: Some(3),
            severity,
            category: "correctness".into(),
            claim: claim.into(),
            trigger: String::new(),
            expected_vs_actual: String::new(),
            evidence: String::new(),
        },
        votes: vec![],
        status: if severity <= Severity::Major {
            Status::Confirmed
        } else {
            Status::Advisory
        },
        members: vec![],
    };
    let review = report(vec![
        finding(Severity::Minor, "small slip"),
        finding(Severity::Nit, "a nit"),
        finding(Severity::Major, "real bug"),
    ]);
    let url = "https://github.com/project/checkout/pull/42";
    file(&stub.root, url, &review).unwrap();
    let calls = stub.calls();
    assert!(calls.contains("<pr>\n<comment>\n<42>"), "{calls}");
    assert_eq!(calls.matches("<issue>\n<create>").count(), 1, "{calls}");
    let bodies = stub.bodies();
    let (comment, task) = bodies.split_once("===").unwrap();
    assert!(
        comment.contains("unverified")
            && comment.contains("small slip")
            && comment.contains("a nit"),
        "{comment}"
    );
    assert!(!comment.contains("real bug"), "{comment}");
    assert!(
        task.contains("real bug") && !task.contains("small slip"),
        "{task}"
    );
}

const PR: &str = "https://github.com/project/checkout/pull/42";

fn advisory_review() -> Report {
    report(
        serde_json::from_value(serde_json::json!([{
            "id":"F1","reporter":0,"round":1,"severity":"minor","claim":"small slip",
            "file":"a.rs","votes":[],"status":"advisory"
        }]))
        .unwrap(),
    )
}

#[test]
fn passing_closing_review_keeps_blind_advisory_without_fixed_blocker() {
    let stub = Stub::new(&serde_json::json!([]));
    let mut blind = advisory_review();
    blind.grade = 7;
    blind.findings.push(serde_json::from_value(serde_json::json!({
        "id":"F2","reporter":0,"round":1,"severity":"major","claim":"blocker",
        "file":"b.rs","votes":[{"reviewer":1,"round":2,"vote":"upheld","evidence":"verified"}],"status":"confirmed"
    })).unwrap());
    blind.store(&stub.root).unwrap();
    let mut closing = report(vec![]);
    closing.head = "b".repeat(40);
    closing.started = 10;
    closing.finished = 20;
    closing.closing = true;
    closing.store(&stub.root).unwrap();
    file(&stub.root, PR, &closing).unwrap();
    assert!(stub.bodies().contains("small slip"));
    assert!(!stub.bodies().contains("blocker"));
    assert!(!stub.calls().contains("<issue>\n<create>"));
}

fn republish(description_changed: bool) {
    let mut stub = Stub::new(&serde_json::json!([]));
    let mut approval = advisory_review();
    file(&stub.root, PR, &approval).unwrap();
    let bodies = stub.bodies();
    let body = bodies.split_once("===").unwrap().0.trim();
    assert!(body.contains("small slip"));
    stub.set(
        "GH_LIST_JSON",
        &serde_json::json!([{"body":body}]).to_string(),
    );
    if description_changed {
        approval.reused_from = Some(approval.head.clone());
        approval.task_fingerprint = Some("edited".into());
    }
    file(&stub.root, PR, &approval).unwrap();
    assert_eq!(stub.calls().matches("<pr>\n<comment>\n<42>").count(), 1);
}

#[test]
fn unchanged_approval_comments_once() {
    republish(false);
}

#[test]
fn description_only_reuse_comments_once() {
    republish(true);
}
