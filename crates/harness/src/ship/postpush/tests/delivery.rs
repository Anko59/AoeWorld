use super::stub::World;
use crate::{
    review::Tier,
    ship::{
        postpush::{
            delivery::{Contributor, Delivery, MESSAGE_LIMIT, closing_lines, own, squash_body},
            marker::{Marker, record},
        },
        review_gate::{graded, publish_calls_with},
    },
};
use std::collections::HashMap;

const URL: &str = "https://github.com/project/checkout/pull/7";

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |key| map.get(key).cloned()
}

fn agent() -> Contributor {
    Contributor::from_env(env(&[
        ("CLAUDECODE", "1"),
        ("CLAUDE_CODE_SESSION_ID", "f119943d"),
        ("SHIP_MODEL", "claude-opus-5-6"),
        ("SHIP_ISSUE", "#1544"),
    ]))
    .unwrap()
}

#[test]
fn claude_code_names_its_session_and_runtime_and_ship_model_names_the_model() {
    let agent = agent();
    assert_eq!(agent.session, "f119943d");
    assert_eq!(agent.runtime, "claude");
    assert_eq!(agent.model, "claude-opus-5-6");
    assert_eq!(agent.issues, [1544]);
    assert_eq!(agent.lane, "standard");
}

#[test]
fn codex_gives_its_thread_and_pi_gives_no_session() {
    let codex =
        Contributor::from_env(env(&[("CODEX_THREAD_ID", "t-9"), ("CODEX_CI", "1")])).unwrap();
    assert_eq!(
        (codex.runtime.as_str(), codex.session.as_str()),
        ("codex", "t-9")
    );
    let pi = Contributor::from_env(env(&[("PI_CODING_AGENT", "1")])).unwrap();
    assert_eq!(
        (pi.runtime.as_str(), pi.session.as_str()),
        ("pi", "unknown")
    );
    let pi =
        Contributor::from_env(env(&[("PI_CODING_AGENT", "1"), ("SHIP_SESSION", "s1")])).unwrap();
    assert_eq!(pi.session, "s1");
}

#[test]
fn two_runtimes_at_once_or_none_say_unknown_unless_ship_agent_says() {
    let both =
        Contributor::from_env(env(&[("CLAUDECODE", "1"), ("PI_CODING_AGENT", "1")])).unwrap();
    assert_eq!(
        (
            both.runtime.as_str(),
            both.session.as_str(),
            both.model.as_str()
        ),
        ("unknown", "unknown", "unknown")
    );
    let named = Contributor::from_env(env(&[("SHIP_AGENT", "human")])).unwrap();
    assert_eq!(named.runtime, "human");
}

#[test]
fn a_bad_issue_is_refused_and_values_stay_on_one_line() {
    for bad in [
        "abc", "0", "-3", "12 13", "1,", ",2", "1,0", "1,+2", "1,#1", "2,none:x", "2,##4",
        "1,4,abc",
    ] {
        assert!(
            Contributor::from_env(env(&[("SHIP_ISSUE", bad)])).is_err(),
            "{bad}"
        );
    }
    let odd = Contributor::from_env(env(&[("SHIP_MODEL", "a\nIssue: #1")])).unwrap();
    assert_eq!(odd.model, "aIssue: #1");
    assert!(!odd.trailers().iter().any(|(_, v)| v.contains('\n')));
}

#[test]
fn one_commit_keeps_its_body_and_joins_its_trailer_block() {
    let message =
        "Title\n\nWhy it changed.\n\nCo-authored-by: Claude <noreply@anthropic.com>".to_owned();
    let body = squash_body(&[message], &agent());
    assert_eq!(
        body,
        "Why it changed.\n\nCo-authored-by: Claude <noreply@anthropic.com>\n\
         Agent-Session: f119943d\nAgent-Runtime: claude\nAgent-Model: claude-opus-5-6\n\
         Lane: standard\nIssue: #1544"
    );
}

#[test]
fn a_commit_without_trailers_or_body_gets_its_own_trailer_block() {
    let body = squash_body(&["Title\n\nWhy.".to_owned()], &agent());
    assert!(
        body.starts_with("Why.\n\nAgent-Session: f119943d\n"),
        "{body}"
    );
    let body = squash_body(&["Title only".to_owned()], &agent());
    assert!(body.starts_with("Agent-Session: f119943d\n"), "{body}");
}

#[test]
fn several_commits_are_listed_as_github_lists_them() {
    let body = squash_body(&["One\n\nFirst.".to_owned(), "Two".to_owned()], &agent());
    assert!(
        body.starts_with("* One\n\nFirst.\n\n* Two\n\nAgent-Session:"),
        "{body}"
    );
}

#[test]
fn a_body_past_githubs_limit_lists_subjects_and_keeps_every_trailer() {
    let plan = "plan line\n".repeat(2_000);
    let messages = vec![format!("Quote the plan\n\n{plan}"), "Second".to_owned()];
    let body = squash_body(&messages, &agent());
    assert!(body.chars().count() < MESSAGE_LIMIT, "{}", body.len());
    assert!(body.starts_with("* Quote the plan\n* Second\n\n"), "{body}");
    assert!(body.ends_with("Lane: standard\nIssue: #1544"), "{body}");
    let many: Vec<String> = (0..3_000).map(|n| format!("Subject {n}")).collect();
    let body = squash_body(&many, &agent());
    assert!(body.chars().count() < MESSAGE_LIMIT, "{}", body.len());
    assert!(body.contains("[cut to fit GitHub's limit]"), "{body}");
    assert!(body.ends_with("Issue: #1544"), "{body}");
}

#[test]
fn commits_dev_already_holds_as_a_squash_are_left_out() {
    let parent = format!("Parent work\n\n{}", "Why the parent changed. ".repeat(4));
    let child = "Child work\n\nWhy the child changed.".to_owned();
    let squash = format!("* {parent}\n\n* Other\n\nAgent-Model: x");
    let kept = own(vec![parent.clone(), child.clone()], &[squash]);
    assert_eq!(kept, vec![child.clone()]);
    let single = format!("{}\nAgent-Model: x", "Why the parent changed. ".repeat(4));
    assert_eq!(own(vec![parent, child.clone()], &[single]), vec![child]);
    let short = "fmt".to_owned();
    assert_eq!(
        own(vec![short.clone()], &["fmt everything".to_owned()]),
        vec![short]
    );
}

#[test]
fn delivery_adds_up_every_review_that_ran_and_counts_reships_by_head() {
    let world = World::new();
    let mut first = graded(&world.root, Tier::Medium, 5);
    first.head = "a".repeat(40);
    (first.started, first.finished, first.rounds) = (100, 400, 2);
    let mut reused = first.clone();
    reused.head = "b".repeat(40);
    reused.reused_from = Some(first.head.clone());
    let mut last = graded(&world.root, Tier::Medium, 8);
    (last.started, last.finished, last.rounds, last.closing) = (1000, 1100, 1, true);
    let history = vec![first, reused, last.clone()];
    let delivery = Delivery::of(&last, &history, Some(&agent()));
    let reviews = delivery.review_yield.as_ref().unwrap();
    assert_eq!(reviews.len(), 2);
    assert_eq!(reviews[0]["started"], 100);
    assert_eq!(reviews[1]["closing"], true);
    assert_eq!(reviews[1]["findings"], serde_json::json!([]));
    assert_eq!(delivery.reviews, 2);
    assert_eq!(delivery.rounds, 3);
    assert_eq!(delivery.review_seconds, 400);
    assert_eq!(delivery.reships, 1);
    assert_eq!(delivery.first_review, 100);
    assert_eq!((delivery.grade, delivery.closing), (8, true));
    assert_eq!(
        Delivery::parse(&format!("x\n{}\ny", delivery.clone().render())),
        Some(delivery)
    );
}

#[test]
fn the_marker_comment_carries_the_delivery_line_and_still_parses_as_a_marker() {
    let world = World::new();
    let report = graded(&world.root, Tier::Low, 9);
    record(&world.root, URL, &report, Some(&agent())).unwrap();
    let calls = world.calls();
    assert!(calls.contains("<!-- aoe-delivery {"), "{calls}");
    assert!(calls.contains("\"session\":\"f119943d\""), "{calls}");
    let rendered = Marker::of(&world.root, &report).unwrap().render();
    let with_line = format!("{rendered}\n{}", Delivery::of(&report, &[], None).render());
    assert_eq!(Marker::parse(&with_line), Marker::parse(&rendered));
}

#[test]
fn auto_merge_takes_the_commit_body_only_when_ship_gives_one() {
    let world = World::new();
    let report = graded(&world.root, Tier::Low, 9);
    let calls =
        publish_calls_with("o/r", "u", &report, "dev", Some("Body\n\nLane: standard")).unwrap();
    let merge = calls.last().unwrap();
    assert_eq!(
        &merge[merge.len() - 2..],
        ["--body", "Body\n\nLane: standard"]
    );
    let calls = publish_calls_with("o/r", "u", &report, "dev", None).unwrap();
    assert!(!calls.last().unwrap().iter().any(|a| a == "--body"));
    let stacked = publish_calls_with("o/r", "u", &report, "parent", Some("Body")).unwrap();
    assert_eq!(stacked.len(), 1, "no merge into a stacked parent");
}

#[test]
fn the_subject_of_a_single_commit_closes_no_issue_and_a_landed_link_is_recognised() {
    use crate::ship::postpush::delivery::harmless_subject;
    let url = "https://github.com/o/r/pull/9";
    assert_eq!(
        harmless_subject("Fix #78: crash on load\n\nBody", url).as_deref(),
        Some("See #78: crash on load (#9)")
    );
    assert_eq!(
        harmless_subject("Fix a crash on load\n\nFixes #78", url),
        None
    );

    let parent =
        "Load a save twice\n\nThe second time it stopped, since the list was empty. Fixes #5";
    let landed = [crate::planning::ship_issue::references(&format!(
        "* {parent}"
    ))];
    assert!(landed[0].contains("See #5"));
    assert!(own(vec![parent.to_owned()], &landed).is_empty());
}

#[test]
fn a_value_holding_the_comment_end_stays_inside_the_hidden_line() {
    let world = World::new();
    let report = graded(&world.root, Tier::Low, 9);
    let odd = Contributor::from_env(env(&[("SHIP_MODEL", "x --> y")])).unwrap();
    let line = Delivery::of(&report, &[], Some(&odd)).render();
    assert_eq!(line.matches("-->").count(), 1, "{line}");
    assert!(line.ends_with(" -->"));
    let parsed = Delivery::parse(&line).unwrap();
    assert_eq!(parsed.contributor.unwrap().model, "x --> y");
}

#[test]
fn a_rule_check_posts_what_it_checked_as_the_review_status() {
    let world = World::new();
    let mut report = graded(&world.root, Tier::High, 10);
    report.model = crate::lanes::revert::RULE_MODEL.into();
    report.summary = format!(
        "Revert lane rule check, no model review: exact revert of #7{}",
        "x".repeat(200)
    );
    let calls = publish_calls_with("o/r", "u", &report, "dev", None).unwrap();
    let status = calls[0]
        .iter()
        .find(|a| a.starts_with("description="))
        .unwrap();
    assert!(
        status
            .starts_with("description=Revert lane rule check, no model review: exact revert of #7")
    );
    assert_eq!(status.chars().count(), "description=".len() + 140);
}

const SESSION: &str = "f119943d-ae37-47f9-95a6-c75012ace0ea";

fn transcript(projects: &std::path::Path, folder: &str, lines: &[&str]) {
    let dir = projects.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{SESSION}.jsonl")), lines.join("\n")).unwrap();
}

#[test]
fn a_claude_session_without_ship_model_names_the_model_of_its_newest_transcript() {
    let projects = tempfile::tempdir().unwrap();
    transcript(
        projects.path(),
        "old-folder",
        &[r#"{"message":{"model":"claude-sonnet-5-6"}}"#],
    );
    std::thread::sleep(std::time::Duration::from_millis(20));
    transcript(
        projects.path(),
        "worktree-folder",
        &[
            r#"{"message":{"model":"claude-haiku-5-5"}}"#,
            r#"{"type":"user"}"#,
            r#"{"message":{"model":"claude-opus-5-6"}}"#,
        ],
    );
    let found = crate::ship::postpush::delivery::model_from_transcript(projects.path(), SESSION);
    assert_eq!(found.as_deref(), Some("claude-opus-5-6"));
    let dir = projects.path().to_str().unwrap();
    let agent = Contributor::from_env(env(&[
        ("CLAUDECODE", "1"),
        ("CLAUDE_CODE_SESSION_ID", SESSION),
        ("AOE_CLAUDE_PROJECTS", dir),
    ]))
    .unwrap();
    assert_eq!(agent.model, "claude-opus-5-6");
    // SHIP_MODEL still wins, and another runtime never reads Claude's records.
    let named = Contributor::from_env(env(&[
        ("CLAUDECODE", "1"),
        ("CLAUDE_CODE_SESSION_ID", SESSION),
        ("AOE_CLAUDE_PROJECTS", dir),
        ("SHIP_MODEL", "m"),
    ]))
    .unwrap();
    assert_eq!(named.model, "m");
    let codex = Contributor::from_env(env(&[
        ("CODEX_THREAD_ID", SESSION),
        ("AOE_CLAUDE_PROJECTS", dir),
    ]))
    .unwrap();
    assert_eq!(codex.model, "unknown");
}

#[test]
fn an_odd_session_id_or_model_reads_nothing() {
    let projects = tempfile::tempdir().unwrap();
    transcript(
        projects.path(),
        "f",
        &[r#"{"message":{"model":"bad model\nIssue: #1"}}"#],
    );
    let read =
        |session| crate::ship::postpush::delivery::model_from_transcript(projects.path(), session);
    assert_eq!(
        read(SESSION),
        None,
        "a model with a space or a newline is refused"
    );
    assert_eq!(read("../f"), None);
    assert_eq!(read(""), None);
}

#[test]
fn the_description_closes_a_finished_issue_and_only_refers_to_a_tracking_one() {
    let agent = agent();
    assert_eq!(closing_lines(Some(&agent), |_| true), ["Closes #1544"]);
    assert_eq!(closing_lines(Some(&agent), |_| false), ["Refs #1544"]);
    assert!(closing_lines(Some(&Contributor::default()), |_| true).is_empty());
}

#[test]
fn a_batch_links_only_named_issues_and_decides_each_separately() {
    let agent = Contributor::from_env(env(&[("SHIP_ISSUE", "42, #12,35")])).unwrap();
    assert_eq!(agent.issues, [42, 12, 35]);
    assert!(squash_body(&[], &agent).ends_with("Issue: #42, #12, #35"));
    assert_eq!(
        closing_lines(Some(&agent), |n| n != 12),
        ["Closes #42", "Refs #12", "Closes #35"]
    );
    let list = (1..5000)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    assert!(Contributor::from_env(env(&[("SHIP_ISSUE", &list)])).is_err());
}

#[test]
fn yield_counts_a_cluster_once_and_keeps_each_source_without_review_text() {
    use serde_json::json;
    let world = World::new();
    let mut report = graded(&world.root, Tier::High, 7);
    report.personas = vec!["spec".into(), "correctness".into()];
    report.findings = serde_json::from_value(json!([{
        "id":"F1", "reporter":0, "round":1, "severity":"major", "claim":"private claim",
        "file":"private file", "votes":[], "status":"confirmed",
        "members":[{"id":"F2","reporter":1,"round":2,"severity":"minor","claim":"private duplicate"}]
    }])).unwrap();
    let line = Delivery::of(&report, &[], None).render();
    assert!(!line.contains("private"));
    let reviews = Delivery::parse(&line).unwrap().review_yield.unwrap();
    assert_eq!(reviews[0]["passed"], false);
    assert_eq!(
        reviews[0]["findings"],
        json!([{
            "reporters":[{"persona":"spec","round":1},{"persona":"correctness","round":2}],
            "severity":"major","status":"confirmed","blocking":true,"test_integrity":false
        }])
    );
    report.findings[0].reporter = crate::review::closing::CARRIED;
    report.findings[0].members.clear();
    report.closing = true;
    let carried = Delivery::of(&report, &[], None);
    assert_eq!(
        carried.review_yield.unwrap()[0]["findings"][0]["reporters"][0]["persona"],
        "carried"
    );
}

#[test]
fn oversized_yield_leaves_a_parseable_delivery_with_totals() {
    let world = World::new();
    let mut report = graded(&world.root, Tier::Low, 9);
    report.personas = vec![">".repeat(11_000)];
    let line = Delivery::of(&report, &[], None).render();
    assert!(line.len() < 1000);
    let parsed = Delivery::parse(&line).unwrap();
    assert_eq!(parsed.reviews, 1);
    assert!(parsed.review_yield.is_none());
}

#[test]
fn description_reuse_preserves_original_advisory_yield_once() {
    let world = World::new();
    let mut original = graded(&world.root, Tier::Medium, 9);
    original.personas = vec!["correctness".into()];
    original.findings = serde_json::from_value(serde_json::json!([{
        "id":"F1","reporter":0,"round":1,"severity":"minor","claim":"slip",
        "file":"a.rs","votes":[],"status":"advisory"
    }]))
    .unwrap();
    let mut reused = original.clone();
    reused.reused_from = Some(original.head.clone());
    reused.task_fingerprint = Some("edited".into());
    reused.finished += 100;
    let delivery = Delivery::of(&reused, &[original, reused.clone()], None);
    let reviews = delivery.review_yield.unwrap();
    assert_eq!(reviews.len(), 1);
    assert_eq!(
        reviews[0]["findings"][0]["reporters"][0]["persona"],
        "correctness"
    );
}

#[test]
fn a_closed_second_issue_blocks_the_draft_and_each_open_one_gets_a_fresh_verdict() {
    use crate::ship::ship_with;
    let (world, mut options) = super::ci_alongside::setup();
    let script = super::ci_alongside::GH.replace(
        "case \"$1 $2\" in",
        r#"if [ "$1 $4" = 'api graphql' ]; then
    case "$(cat)" in
      *'"number":12'*) cat "$GH_DIR/first" ;;
      *'"number":34'*) cat "$GH_DIR/second" ;;
      *) exit 2 ;;
    esac
    exit 0
fi
case "$1 $2" in"#,
    );
    world.script("gh", &script);
    let answer = |file, state: &str, body: &str| {
        world.answer(
            file,
            &serde_json::json!({"data":{"repository":{"issue":{
                "state": state, "body": body, "issueType":{"name":"Task"},
                "subIssuesSummary":{"total":0, "completed":0}
            }}}})
            .to_string(),
        );
    };
    options.contributor = Some(Box::new(
        Contributor::from_env(env(&[("SHIP_ISSUE", "12,34")])).unwrap(),
    ));
    answer("first", "OPEN", "");
    answer("second", "CLOSED", "");
    let err = ship_with(&world.root, &options, &|_, _, _, _, _| {
        panic!("early review")
    })
    .unwrap_err();
    assert!(err.to_string().contains("34 names a closed issue"), "{err}");
    assert!(!world.calls().contains("pr create"));
    answer("second", "OPEN", "");
    options.title = Some("Fixes #56".into());
    ship_with(&world.root, &options, &|root, tier, _, _, _| {
        answer("second", "OPEN", "- [ ] another task");
        Ok(graded(root, tier, 9))
    })
    .unwrap();
    let body =
        std::fs::read_to_string(world.temp.path().join("gh-answers/submitted-body")).unwrap();
    assert!(body.ends_with("Closes #12\nRefs #34\n"), "{body}");
    let calls = world.calls();
    assert!(
        calls.contains("See #56") && !calls.contains("Fixes #56"),
        "{calls}"
    );
    assert!(calls.contains("Issue: #12, #34"), "{calls}");
}
