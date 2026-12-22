use super::rules;
use crate::lanes::{
    Change, Lane, classify,
    issue::{self, Facts},
};
use serde_json::{Value, json};
use std::cell::RefCell;

fn lane(paths: &[&str], kind: &str, source: &str, lines: Option<u64>) -> Lane {
    let paths: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
    let facts = Facts {
        kind: kind.into(),
        source: source.into(),
        ..Facts::default()
    };
    classify(
        &rules(),
        &Change {
            branch: "task/1-x",
            paths: &paths,
            issue: Some(&facts),
            lines,
            ..Change::default()
        },
    )
    .lane
}

const GAME: &[&str] = &["crates/simulation/src/lib.rs"];

#[test]
fn a_small_bug_fix_is_the_small_fix_lane_and_a_big_or_plain_task_is_not() {
    assert_eq!(lane(GAME, "Bug", "", Some(60)), Lane::SmallFix);
    assert_eq!(lane(GAME, "Bug", "playtest", Some(1)), Lane::SmallFix);
    assert_eq!(lane(GAME, "Bug", "", Some(61)), Lane::Standard);
    assert_eq!(lane(GAME, "Bug", "", None), Lane::Standard);
    assert_eq!(lane(GAME, "Task", "agent", Some(5)), Lane::Standard);
    assert_eq!(lane(GAME, "", "", Some(5)), Lane::Standard);
}

#[test]
fn a_review_finding_issue_is_the_follow_up_lane_at_any_size() {
    assert_eq!(
        lane(GAME, "Task", "review-finding", Some(900)),
        Lane::FollowUp
    );
    assert_eq!(lane(GAME, "Task", "review-finding", None), Lane::FollowUp);
    // A small Bug is the more specific lane.
    assert_eq!(lane(GAME, "Bug", "review-finding", Some(3)), Lane::SmallFix);
}

#[test]
fn paths_outrank_the_issue_so_the_floors_and_narrow_lanes_hold() {
    let harness = ["crates/harness/src/main.rs"];
    assert_eq!(
        lane(&harness, "Bug", "review-finding", Some(2)),
        Lane::Harness
    );
    assert_eq!(lane(&["docs/site.md"], "Bug", "", Some(2)), Lane::Docs);
    assert_eq!(lane(&["Cargo.lock"], "Bug", "", Some(2)), Lane::AgentBump);
    assert!(Lane::SmallFix.floor_review() && Lane::FollowUp.floor_review());
    assert!(!Lane::Standard.floor_review() && !Lane::Harness.floor_review());
}

#[test]
fn without_an_issue_the_lane_is_the_paths_alone() {
    let paths: Vec<String> = GAME.iter().map(|p| (*p).to_owned()).collect();
    let change = Change {
        branch: "x",
        paths: &paths,
        lines: Some(1),
        ..Change::default()
    };
    assert_eq!(classify(&rules(), &change).lane, Lane::Standard);
}

#[test]
fn the_decision_line_says_the_review_runs_at_the_floor() {
    let paths: Vec<String> = GAME.iter().map(|p| (*p).to_owned()).collect();
    let facts = Facts {
        kind: "Bug".into(),
        ..Facts::default()
    };
    let decision = classify(
        &rules(),
        &Change {
            branch: "x",
            paths: &paths,
            issue: Some(&facts),
            lines: Some(4),
            ..Change::default()
        },
    );
    let line = decision.line();
    assert!(
        line.starts_with("lane: small-fix (closes a Bug and adds at most 60 lines)"),
        "{line}"
    );
    assert!(line.ends_with("runs at the floor, never above"), "{line}");
}

#[test]
fn the_small_fix_limit_is_the_levels_limit_of_the_lowest_level() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gates/levels.json");
    let levels: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let over = levels["floor"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|rule| {
            rule["min_changed_lines"]
                .as_u64()
                .filter(|_| rule["level"] == "medium")
        })
        .unwrap();
    assert_eq!(rules().small_fix_max_lines + 1, over);
}

#[test]
fn the_facts_come_from_one_query_and_a_missing_issue_is_an_error() {
    let calls = RefCell::new(0);
    let graphql = |_: &str, variables: &Value| -> Result<Value, String> {
        *calls.borrow_mut() += 1;
        assert_eq!(variables["number"], 1544);
        Ok(json!({"data": {"repository": {"issue": {
            "state": "OPEN", "body": "- [ ] x",
            "issueType": {"name": "Bug"},
            "issueFieldValues": {"nodes": [
                {"__typename": "IssueFieldSingleSelectValue", "name": "review-finding", "field": {"name": "Source"}},
                {"__typename": "IssueFieldSingleSelectValue", "name": "P1", "field": {"name": "Priority"}}
            ]}
        }}}}))
    };
    let facts = issue::read(&graphql, ("o", "r"), 1544).unwrap();
    assert_eq!(
        facts,
        Facts {
            kind: "Bug".into(),
            source: "review-finding".into(),
            children: (0, 0),
            open_boxes: true,
            open: true,
        }
    );
    assert_eq!(*calls.borrow(), 1);
    let missing = |_: &str, _: &Value| -> Result<Value, String> {
        Ok(json!({"data": {"repository": {"issue": null}}}))
    };
    assert!(issue::read(&missing, ("o", "r"), 9).is_err());
}

#[test]
fn added_lines_follow_the_levels_count_with_a_binary_file_above_the_limit() {
    assert_eq!(issue::count("3\t1\ta.rs\n10\t0\tb.rs\n"), 13);
    assert_eq!(issue::count("-\t-\timage.png\n"), 61);
    assert_eq!(issue::count(""), 0);
}
