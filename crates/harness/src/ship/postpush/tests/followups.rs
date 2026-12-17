use super::{ci_alongside::setup, robustness::remote_commit, stub::World};
use crate::ship::{
    Options, git,
    review_gate::graded,
    ship_with,
    tests::{offline, run},
};
use std::io::Write;

#[test]
fn refused_refresh_does_not_authorize_an_unchanged_forced_retry() {
    let world = World::new();
    let start = world.head();
    run(&world.root, &["push", "-q", "origin", "feature"]);
    let ordinary = remote_commit(&world, &[&start], "Human", "human@example.com");
    // Transfer the object separately: publishing from another writer must not update our ref.
    run(
        &world.root,
        &[
            "push",
            "-q",
            "origin",
            &format!("{ordinary}:refs/heads/object-transfer"),
        ],
    );
    run(
        &world.origin(),
        &["update-ref", "refs/heads/feature", &ordinary],
    );
    let forced = Options {
        force: true,
        ..offline()
    };
    for attempt in 1..=2 {
        let error = crate::ship::ship(&world.root, &forced)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("refusing push"),
            "attempt {attempt}: {error}"
        );
        assert_eq!(
            git::lease::tracking(&world.root, "feature").as_deref(),
            Some(start.as_str()),
            "refused refresh must not change the next attempt's lease"
        );
        assert!(
            git::git(&world.root, &["ls-remote", "origin", "refs/heads/feature"])
                .unwrap()
                .starts_with(&ordinary)
        );
        writeln!(
            std::io::stdout(),
            "forced retry {attempt}: {error}; ordinary remote commit protected"
        )
        .unwrap();
    }
}

#[test]
fn default_ship_handles_only_the_github_dev_merge_race_during_review() {
    for github_merge in [true, false] {
        let world = World::new();
        let start = world.head();
        run(&world.root, &["push", "-q", "origin", "feature"]);
        let dev = world.move_dev("dev-only", "dev ahead before ship");
        run(&world.root, &["fetch", "-q", "origin", "dev"]);
        let tip = if github_merge {
            remote_commit(&world, &[&start, &dev], "GitHub", "noreply@github.com")
        } else {
            remote_commit(&world, &[&start], "Human", "human@example.com")
        };
        run(
            &world.root,
            &[
                "push",
                "-q",
                "origin",
                &format!("{tip}:refs/heads/object-transfer"),
            ],
        );
        let options = Options {
            no_review: false,
            ..offline()
        };
        assert!(!options.force);
        let result = ship_with(&world.root, &options, &|root, tier, _, _, _| {
            let report = crate::ship::review_gate::graded(root, tier, 9);
            run(&world.origin(), &["update-ref", "refs/heads/feature", &tip]);
            Ok(report)
        });
        let remote = git::git(&world.root, &["ls-remote", "origin", "refs/heads/feature"]).unwrap();
        if github_merge {
            let shipped = result.unwrap();
            assert!(
                shipped.recheck.is_none(),
                "dev stayed fixed throughout ship"
            );
            assert!(remote.starts_with(&shipped.head));
            writeln!(
                std::io::stdout(),
                "default ship: GitHub dev merge replaced after review, without SHIP_FORCE; {remote}"
            )
            .unwrap();
        } else {
            assert!(result.is_err(), "ordinary writer must be protected");
            assert!(remote.starts_with(&tip));
            writeln!(
                std::io::stdout(),
                "default ship: ordinary remote commit refused and retained"
            )
            .unwrap();
        }
    }
}

#[test]
fn next_cli_pins_every_lookup_to_origin_despite_gh_host() {
    let mut world = World::new();
    world.set("GH_HOST", "enterprise.example");
    let head = world.head();
    // A long discussion still reads all pages from the origin host.
    world.answer("list.json", &serde_json::json!([{"data":{"repository":{"pullRequests":{"nodes":[
        {"number":5,"title":"Needs review","headRefOid":head,"autoMergeRequest":{},"comments":{"totalCount":21,"nodes":[]}}
    ]}}}}]).to_string());
    let body = format!(
        "`harness/review` was not carried to {}: policy changed",
        &head[..12]
    );
    world.answer(
        "comments-5.json",
        &serde_json::json!([[{"id":1,"body":body}],[]]).to_string(),
    );
    world.answer("tree.json", &super::stub::tree(&[(1, "Ready task", &[])]));
    let output = world.cli("next");
    assert!(output.status.success(), "{output:?}");
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(out.contains("#1 Ready task"), "{out}");
    assert!(
        out.contains("#5 Needs review — reship: policy changed"),
        "{out}"
    );
    let calls = world.calls();
    let requests: Vec<_> = calls
        .split("---\n")
        .filter(|c| c.starts_with("<api>\n"))
        .collect();
    assert_eq!(
        requests.len(),
        4,
        "PR, comments, issues, staleness of the pick: {calls}"
    );
    for request in requests {
        assert!(
            request.contains("<--hostname>\n<github.com>"),
            "origin hostname missing: {request}"
        );
    }
}

#[test]
fn default_ship_keeps_a_safe_fast_forward_after_the_recheck_rebase() {
    let world = World::new();
    run(&world.root, &["push", "-q", "origin", "feature"]);
    let shipped = ship_with(
        &world.root,
        &Options {
            no_review: false,
            ..offline()
        },
        &|root, tier, _, _, _| {
            let report = crate::ship::review_gate::graded(root, tier, 9);
            let dev = world.move_dev("new-dev", "moved during review");
            // This ordinary remote tip is included in the rebased evidence head,
            // even though it is not an ancestor of the ship's starting head.
            run(&world.origin(), &["update-ref", "refs/heads/feature", &dev]);
            Ok(report)
        },
    )
    .unwrap();
    assert!(shipped.recheck.is_some());
    assert!(
        git::git(&world.root, &["ls-remote", "origin", "refs/heads/feature"])
            .unwrap()
            .starts_with(&shipped.head)
    );
}

#[test]
fn ship_succeeds_when_filing_findings_in_the_tree_fails_after_publication() {
    let (world, options) = setup();
    ship_with(&world.root, &options, &|root, tier, _, _, _| {
        use crate::review::protocol::{Finding, Reported, Severity, Status};
        let mut report = graded(root, tier, 9);
        report.findings.push(Finding {
            id: "F1".into(),
            reporter: 0,
            round: 1,
            reported: Reported {
                file: "crates/server/a.rs".into(),
                line: Some(1),
                severity: Severity::Minor,
                category: "test".into(),
                claim: "broken".into(),
                trigger: String::new(),
                expected_vs_actual: String::new(),
                evidence: String::new(),
            },
            votes: vec![],
            status: Status::Confirmed,
            members: vec![],
        });
        Ok(report)
    })
    .unwrap();
    let calls = world.calls();
    // This world has no planning metadata, so filing warns; the ship still succeeds.
    assert!(calls.contains("graphql"), "{calls}");
    assert!(!calls.contains("issue comment"), "{calls}");
    assert!(!calls.contains("issue close"), "{calls}");
}

#[test]
fn pull_request_state_parses_githubs_json_for_drafts_and_armed_auto_merge() {
    use crate::ship::postpush::draft::PrState;
    // A failed review leaves exactly this: a draft with no auto-merge (#518, 2026-10-21).
    let draft = PrState::parse(r#"{"isDraft":true,"autoMergeRequest":null}"#).unwrap();
    assert!(draft.is_draft && !draft.armed());
    let armed = PrState::parse(
        r#"{"isDraft":false,"autoMergeRequest":{"enabledAt":"2026-10-21T00:00:00Z","mergeMethod":"SQUASH"}}"#,
    )
    .unwrap();
    assert!(!armed.is_draft && armed.armed());
    assert!(
        PrState::parse("true false").is_err(),
        "jq-style text is not accepted"
    );
}
