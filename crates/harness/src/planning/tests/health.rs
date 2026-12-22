use crate::planning::{health, tree::Issue};
use serde_json::{Value, json};
use std::cell::RefCell;

/// 2026-12-09T00:00:00Z
const NOW: i64 = 1_796_774_400;

fn issue(number: u64, kind: &str, title: &str) -> Issue {
    Issue {
        id: format!("I_{number}"),
        number,
        title: title.into(),
        kind: kind.into(),
        updated: "2026-12-08T10:00:00Z".into(),
        activity: "2026-12-08T10:00:00Z".into(),
        ..Default::default()
    }
}

fn tree() -> Vec<Issue> {
    let mut goal = issue(1, "Goal", "Goal with metric");
    goal.fields.insert("Metric".into(), "late.size".into());
    let bare_goal = issue(2, "Goal", "Goal bare");
    let mut stalled = issue(10, "Story", "Stalled story @someone");
    (stalled.parent, stalled.status) = (Some(1), "In progress".into());
    stalled.updated = "2026-11-20T00:00:00Z".into();
    let mut busy = issue(11, "Story", "Busy story");
    (busy.parent, busy.status, busy.children) = (Some(1), "In progress".into(), (2, 1));
    busy.updated = "2026-11-20T00:00:00Z".into();
    let mut held = issue(14, "Story", "Held open by a box");
    (held.parent, held.status, held.children) = (Some(2), "Backlog".into(), (2, 2));
    (held.updated, held.open_boxes) = ("2026-11-20T00:00:00Z".into(), true);
    let mut fresh = issue(12, "Story", "Fresh story");
    (fresh.parent, fresh.status) = (Some(2), "In progress".into());
    let mut merged = issue(13, "Story", "Merged story");
    (merged.parent, merged.merged_check) = (Some(2), true);
    let mut task = issue(20, "Task", "Quiet task");
    (task.parent, task.status) = (Some(10), "In progress".into());
    task.assignees = vec!["anko".into()];
    task.activity = "2026-11-25T00:00:00Z".into();
    let orphan = issue(21, "Bug", "Orphan bug");
    let ours = issue(99, "Task", health::TITLE);
    vec![
        goal, bare_goal, stalled, busy, held, fresh, merged, task, orphan, ours,
    ]
}

#[test]
fn the_report_names_each_kind_of_rot_and_counts_work_per_goal() {
    let body = health::render(&tree(), NOW);
    let section = |title: &str| {
        let start = body
            .find(&format!("## {title}"))
            .unwrap_or_else(|| panic!("{title}\n{body}"));
        body[start..].split("\n## ").next().unwrap().to_owned()
    };
    let stalled = section("Stories In progress");
    assert!(
        stalled.contains("#10") && stalled.contains("quiet 19 days"),
        "{stalled}"
    );
    assert!(
        !stalled.contains("#11") && !stalled.contains("#12"),
        "{stalled}"
    );
    assert!(stalled.contains("@\u{200b}someone"), "mentions never ping");
    assert!(stalled.contains("#14"), "a Backlog Story too: {stalled}");
    assert!(section("Stories whose branch merged").contains("#13"));
    let orphans = section("Tasks and Bugs with no parent");
    assert!(
        orphans.contains("#21") && !orphans.contains("#99"),
        "{orphans}"
    );
    let no_metric = section("Goals without a Metric");
    assert!(
        no_metric.contains("#2") && !no_metric.contains("#1 "),
        "{no_metric}"
    );
    let taken = section("Taken or In progress work");
    assert!(
        taken.contains("#20") && taken.contains("anko") && taken.contains("14 days"),
        "{taken}"
    );
    let table = section("Open work per goal");
    // Goal 1: stories 10 and 11 and task 20 (under 10), all In progress.
    assert!(
        table.contains("| #1 Goal with metric | 0 | 0 | 3 | 0 | 0 |"),
        "{table}"
    );
    // Goal 2: story 14 Backlog, story 12 In progress, story 13 without a status.
    assert!(
        table.contains("| #2 Goal bare | 1 | 0 | 1 | 0 | 1 |"),
        "{table}"
    );
}

#[test]
fn a_clean_tree_says_none() {
    let body = health::render(&[], NOW);
    assert_eq!(body.matches("\nnone\n").count(), 6, "{body}");
}

#[test]
fn the_merged_note_is_found_in_a_body() {
    use crate::planning::tree::merged_note;
    assert!(merged_note(
        "x\nBranch b merged in #1234: check whether the ask is met."
    ));
    assert!(!merged_note("merged in #: check"));
    assert!(!merged_note("merged in #12 and that is all"));
}

#[test]
fn an_existing_issue_is_edited_in_place_with_one_call() {
    let calls = RefCell::new(Vec::new());
    let graphql = |query: &str, variables: &Value| -> health::Result<Value> {
        calls
            .borrow_mut()
            .push((query.to_owned(), variables.clone()));
        Ok(json!({"data": {}}))
    };
    let said = health::publish(&graphql, &tree(), ("o", "r"), "BODY").unwrap();
    assert_eq!(said, "edited #99");
    let calls = calls.into_inner();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].0.contains("updateIssue"));
    assert_eq!(calls[0].1, json!({"id": "I_99", "body": "BODY"}));
}

#[test]
fn a_missing_issue_is_created_once_as_a_task_without_a_parent() {
    let calls = RefCell::new(Vec::new());
    let graphql = |query: &str, variables: &Value| -> health::Result<Value> {
        calls
            .borrow_mut()
            .push((query.to_owned(), variables.clone()));
        Ok(if query.starts_with("query") {
            json!({"data": {"repository": {"id": "R", "issueTypes": {"nodes": [{"id": "T_TASK", "name": "Task"}]}}}})
        } else {
            json!({"data": {"createIssue": {"issue": {"number": 1700}}}})
        })
    };
    let said = health::publish(&graphql, &[], ("o", "r"), "BODY").unwrap();
    assert_eq!(said, "created #1700");
    let calls = calls.into_inner();
    assert_eq!(calls.len(), 2);
    assert!(calls[1].0.contains("createIssue") && !calls[1].0.contains("parent"));
    assert_eq!(
        calls[1].1,
        json!({"repositoryId": "R", "title": "Roadmap health", "body": "BODY", "issueTypeId": "T_TASK"})
    );
}

#[test]
fn the_report_issue_is_never_ready_work() {
    let issues = tree();
    let ready: Vec<u64> = crate::planning::next::rank(&issues, 0)
        .iter()
        .map(|i| i.number)
        .collect();
    assert!(!ready.contains(&99) && ready.contains(&21), "{ready:?}");
}
