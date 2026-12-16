mod commands;
mod drift;
mod duel;
mod experiment;
mod experiment_guard;
mod health;
mod roadmap;
mod story;

use super::{next, setup, tree};
use serde_json::{Value, json};
use std::cell::RefCell;

fn item(number: u64, labels: &[&str], created: &str) -> tree::Issue {
    tree::Issue {
        number,
        title: format!("issue {number}"),
        url: format!("https://github.com/o/r/issues/{number}"),
        created: created.into(),
        labels: labels.iter().map(|l| (*l).to_owned()).collect(),
        ..Default::default()
    }
}

#[test]
fn labels_rank_as_before_priority_then_oldest_and_blocked_waits() {
    let issues = [
        item(1, &["priority:critical"], "2026-01-02"),
        item(2, &["priority:critical"], "2026-01-01"),
        item(3, &["priority:high"], "2025-01-01"),
        item(4, &["priority:medium"], "2025-01-01"),
        item(5, &[], "2020-01-01"),
        item(6, &["priority:critical", "blocked"], "2010-01-01"),
        item(7, &["priority:low"], "2010-01-01"),
    ];
    let ranked: Vec<u64> = next::rank(&issues, 0).iter().map(|i| i.number).collect();
    assert_eq!(ranked, [2, 1, 3, 4, 5, 7]);
}

#[test]
fn the_tree_decides_before_labels_type_blockers_takers_and_a_story_in_flight() {
    let mut story = item(10, &[], "2026-01-01");
    story.kind = "Story".into();
    story.status = "In progress".into();
    let mut under_story = item(11, &[], "2026-03-01");
    under_story.kind = "Task".into();
    under_story.parent = Some(10);
    let mut p0 = item(12, &["priority:low"], "2026-02-01");
    p0.fields.insert("Priority".into(), "P0".into());
    let mut blocked = item(13, &[], "2020-01-01");
    blocked.blocked_by = vec![12];
    let mut taken = item(14, &[], "2020-01-01");
    taken.assignees = vec!["someone".into()];
    let mut working = item(15, &[], "2020-01-01");
    working.status = "In progress".into();
    let mut goal = item(16, &[], "2020-01-01");
    goal.kind = "Goal".into();
    let issues = [story, under_story, p0, blocked, taken, working, goal];
    let ranked: Vec<u64> = next::rank(&issues, 0).iter().map(|i| i.number).collect();
    assert_eq!(ranked, [11, 12]);
    let said = next::describe(next::rank(&issues, 0)[0], &issues);
    assert!(
        said.starts_with("#11 issue 11\n") && said.contains("under #10 issue 10 (Story)"),
        "{said}"
    );
}

fn node(number: u64) -> Value {
    json!({
        "number": number, "title": "T", "url": "u", "createdAt": "2026-12-01T00:00:00Z",
        "issueType": {"name": "Task"}, "parent": {"number": 3}, "status": {"name": "Todo"},
        "assignees": {"nodes": []}, "labels": {"nodes": [{"name": "area:e2e"}]},
        "blockedBy": {"nodes": [{"number": 4, "state": "OPEN"}, {"number": 5, "state": "CLOSED"}]},
        "subIssuesSummary": {"total": 2, "completed": 1},
        "issueFieldValues": {"nodes": [
            {"__typename": "IssueFieldSingleSelectValue", "name": "P1", "field": {"name": "Priority"}},
            {"__typename": "IssueFieldTextValue", "value": "late.size.units", "field": {"name": "Metric"}}
        ]}
    })
}

#[test]
fn one_issue_node_reads_into_its_type_parent_status_open_blockers_and_fields() {
    let issue = tree::issue(&node(9));
    assert_eq!(
        (
            issue.number,
            issue.kind.as_str(),
            issue.parent,
            issue.status.as_str()
        ),
        (9, "Task", Some(3), "Todo")
    );
    assert_eq!(issue.blocked_by, [4], "a closed blocker no longer blocks");
    assert_eq!(issue.children, (2, 1));
    assert_eq!(issue.fields["Priority"], "P1");
    assert_eq!(issue.fields["Metric"], "late.size.units");
}

#[test]
fn the_tree_is_read_page_by_page_with_the_cursor() {
    let calls = RefCell::new(Vec::new());
    let graphql = |variables: &Value| -> tree::Result<Value> {
        calls.borrow_mut().push(variables["after"].clone());
        let first = variables["after"].is_null();
        Ok(json!({"data": {"repository": {"issues": {
            "pageInfo": {"hasNextPage": first, "endCursor": "c1"},
            "nodes": [node(if first { 1 } else { 2 })]
        }}}}))
    };
    let issues = tree::read(&graphql, "o", "r", false).unwrap();
    assert_eq!(issues.iter().map(|i| i.number).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(calls.into_inner(), [Value::Null, json!("c1")]);
    let broken = |_: &Value| -> tree::Result<Value> { Ok(json!({"errors": ["x"]})) };
    assert!(tree::read(&broken, "o", "r", false).is_err());
}

fn existing() -> Value {
    json!({"data": {
        "repositoryOwner": {"id": "OWNER"},
        "repository": {
            "issueTypes": {"nodes": [{"name": "Task"}, {"name": "Bug"}, {"name": "Feature"}]},
            "issueFields": {"nodes": [{"name": "Size", "options": [{"name": "S"}, {"name": "M"}]}]}
        }
    }})
}

#[test]
fn setup_creates_only_what_is_missing_and_reports_missing_options() {
    let (calls, said) = setup::plan(&existing()).unwrap();
    // Goal, Story and Experiment, then Priority, Area, Source and Metric; Size exists.
    assert_eq!(calls.len(), 7);
    assert!(calls[0].0.contains("createIssueType") && calls[0].1["name"] == "Goal");
    assert_eq!(calls[0].1["ownerId"], "OWNER");
    let metric = calls.iter().find(|c| c.1["name"] == "Metric").unwrap();
    assert_eq!(
        (metric.1["dataType"].clone(), metric.1["options"].clone()),
        (json!("TEXT"), Value::Null)
    );
    let priority = calls.iter().find(|c| c.1["name"] == "Priority").unwrap();
    assert_eq!(
        priority.1["options"][0],
        json!({"name": "P0", "color": "GRAY", "priority": 1})
    );
    assert!(
        said.iter()
            .any(|l| l == "field Size: exists; options missing, add them by hand: L"),
        "{said:?}"
    );
    assert!(said.iter().any(|l| l == "type Task: exists"));
}

#[test]
fn setup_without_apply_changes_nothing_and_with_apply_runs_each_creation_once() {
    let calls = RefCell::new(0);
    let graphql = |query: &str, _: &Value| -> setup::Result<Value> {
        if query.starts_with("mutation") {
            *calls.borrow_mut() += 1;
            return Ok(json!({"data": {}}));
        }
        Ok(existing())
    };
    setup::run(&graphql, "o", "r", false).unwrap();
    assert_eq!(*calls.borrow(), 0);
    setup::run(&graphql, "o", "r", true).unwrap();
    assert_eq!(*calls.borrow(), 7);
    let no_owner = |_: &str, _: &Value| -> setup::Result<Value> { Ok(json!({"data": {}})) };
    assert!(setup::run(&no_owner, "o", "r", false).is_err());
}

#[test]
fn only_the_configured_red_tracker_promotes_ready_nightly_flakes() {
    let mut tracker = item(1141, &["priority:critical"], "2025");
    tracker.title = "CI on dev: red".into();
    let mut story = item(1, &[], "2026");
    story.status = "In progress".into();
    story.kind = "Story".into();
    let mut urgent = item(2, &["priority:critical"], "2026");
    urgent.parent = Some(1);
    let flaky = |n, date| {
        let mut bug = item(n, &["agent-found"], date);
        bug.kind = "Bug".into();
        bug.title = format!("Flaky e2e test: camera test {n} [webgpu]");
        bug
    };
    let mut blocked = flaky(3, "2024");
    blocked.blocked_by.push(2);
    let mut taken = flaky(4, "2024");
    taken.assignees.push("tester".into());
    let mut other = flaky(5, "2025");
    other.labels.clear();
    let mut issues = [
        tracker,
        story,
        urgent,
        blocked,
        taken,
        other,
        flaky(7, "2027"),
        flaky(6, "2026"),
    ];
    let order = |issues: &[tree::Issue]| {
        next::rank(issues, 1141)
            .into_iter()
            .map(|i| i.number)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&issues), [6, 7, 2, 5]);
    issues[0].title = "CI on dev: green".into();
    issues[5].title = "CI on dev: red".into();
    assert_eq!(order(&issues), [2, 5, 6, 7]);
    assert_eq!(order(&issues[1..]), [2, 5, 6, 7]);
}
