use crate::planning::{link, take, tree::Issue};
use serde_json::{Value, json};
use std::cell::RefCell;

#[test]
fn type_and_parent_lines_leave_the_header_make_issue_already_reads() {
    let input = "Fix the breach\nlabels: area:combat\ntype: Bug\nparent: #1600\n\nBody\n\nmore";
    let (rest, placement) = link::split(input).unwrap();
    assert_eq!(rest, "Fix the breach\nlabels: area:combat\n\nBody\n\nmore");
    assert_eq!(
        placement,
        link::Placement {
            kind: Some("Bug".into()),
            parent: Some(1600),
            ..Default::default()
        }
    );
    let (rest, placement) = link::split("Title\n\nBody").unwrap();
    assert_eq!(
        (rest.as_str(), placement.is_empty()),
        ("Title\n\nBody", true)
    );
    // The title is never read as a type line, and bad values are refused.
    assert!(link::split("type: Bug\n\nBody").unwrap().1.is_empty());
    assert!(link::split("T\ntype: Feature\n\nB").is_err());
    assert!(link::split("T\nparent: x\n\nB").is_err());
    assert!(link::split("T\ntype: Bug\ntype: Task\n\nB").is_err());
}

#[test]
fn the_tree_keeps_its_shape() {
    assert!(link::allowed_under(Some("Task"), "Story").is_ok());
    assert!(link::allowed_under(None, "Goal").is_ok());
    assert!(link::allowed_under(Some("Story"), "Goal").is_ok());
    assert!(link::allowed_under(Some("Story"), "Story").is_err());
    assert!(link::allowed_under(Some("Goal"), "Goal").is_err());
    assert!(
        link::allowed_under(Some("Bug"), "")
            .unwrap_err()
            .contains("issue with no type")
    );
}

fn ids(parent_kind: &str) -> Value {
    json!({"data": {"repository": {
        "issueTypes": {"nodes": [{"id": "T_TASK", "name": "Task"}, {"id": "T_BUG", "name": "Bug"}, {"name": "Story", "id": "T_STORY"}]},
        "issue": {"id": "I_NEW"},
        "parent": {"id": "I_PARENT", "issueType": {"name": parent_kind}}
    }}})
}

#[test]
fn placing_sets_the_type_then_hangs_the_issue_under_its_parent() {
    let placement = link::Placement {
        kind: Some("Bug".into()),
        parent: Some(7),
        ..Default::default()
    };
    let calls = link::mutations(&ids("Story"), &placement).unwrap();
    assert_eq!(calls.len(), 2);
    assert!(calls[0].0.contains("updateIssueIssueType"));
    assert_eq!(
        calls[0].1,
        json!({"issueId": "I_NEW", "issueTypeId": "T_BUG"})
    );
    assert!(calls[1].0.contains("addSubIssue"));
    assert_eq!(
        calls[1].1,
        json!({"issueId": "I_PARENT", "subIssueId": "I_NEW"})
    );
    assert!(link::mutations(&ids("Task"), &placement).is_err());
    let unknown = link::Placement {
        kind: Some("Goal".into()),
        parent: None,
        ..Default::default()
    };
    assert!(
        link::mutations(&ids("Story"), &unknown)
            .unwrap_err()
            .contains("planning-setup")
    );
    assert_eq!(
        link::number_of("https://github.com/o/r/issues/1612\n"),
        Some(1612)
    );
}

#[test]
fn a_refused_placement_is_caught_before_anything_is_opened() {
    let answer = |parent: Value| {
        move |_: &str, _: &Value| -> link::Result<Value> {
            Ok(
                json!({"data": {"repository": {"issueTypes": {"nodes": [{"name": "Task"}]}, "parent": parent}}}),
            )
        }
    };
    let task_under_story = link::Placement {
        kind: Some("Task".into()),
        parent: Some(3),
        ..Default::default()
    };
    assert!(
        link::precheck(
            &answer(json!({"issueType": {"name": "Story"}})),
            ("o", "r"),
            &task_under_story
        )
        .is_ok()
    );
    assert!(
        link::precheck(
            &answer(json!({"issueType": {"name": "Task"}})),
            ("o", "r"),
            &task_under_story
        )
        .is_err()
    );
    assert!(
        link::precheck(&answer(Value::Null), ("o", "r"), &task_under_story)
            .unwrap_err()
            .contains("not found")
    );
    let goal = link::Placement {
        kind: Some("Goal".into()),
        parent: None,
        ..Default::default()
    };
    assert!(
        link::precheck(&answer(Value::Null), ("o", "r"), &goal)
            .unwrap_err()
            .contains("no issue type Goal")
    );
}

fn task(number: u64) -> Issue {
    Issue {
        number,
        title: "Breach rule for blocking buildings!".into(),
        kind: "Task".into(),
        ..Default::default()
    }
}

#[test]
fn only_ready_work_is_taken_and_its_branch_is_named_after_it() {
    assert_eq!(
        take::branch(1601, "Breach rule for blocking buildings!"),
        "task/1601-breach-rule-for-blocking-buildings"
    );
    assert_eq!(take::branch(9, "!!"), "task/9");
    let mut blocked = task(1);
    blocked.blocked_by = vec![2];
    let mut taken = task(3);
    taken.assignees = vec!["other".into()];
    let mut story = task(4);
    story.kind = "Story".into();
    let mut reviewing = task(5);
    reviewing.status = "In review".into();
    for (issue, says) in [
        (blocked, "blocked by #2"),
        (taken, "taken by other"),
        (story, "is a Story"),
        (reviewing, "is In review"),
    ] {
        assert!(take::refusal(&issue).unwrap().contains(says), "{says}");
    }
    assert!(take::refusal(&task(6)).is_none());
}

#[test]
fn taking_assigns_the_caller_and_sets_in_progress_and_refusing_changes_nothing() {
    let calls = RefCell::new(Vec::new());
    let graphql = |query: &str, variables: &Value| -> take::Result<Value> {
        calls
            .borrow_mut()
            .push((query.to_owned(), variables.clone()));
        Ok(json!({"data": {
            "viewer": {"id": "U_ME", "login": "Anko59"},
            "repository": {
                "planningStatuses": {"nodes": [{"id": "S_TODO", "name": "Todo"}, {"id": "S_DOING", "name": "In progress"}]},
                "issue": {"id": "I_7"}
            }
        }}))
    };
    let branch = take::take(&graphql, &[task(7)], ("o", "r"), 7).unwrap();
    assert_eq!(branch, "task/7-breach-rule-for-blocking-buildings");
    let calls = calls.into_inner();
    // Ids, the assignment, the re-read of the assignees, then the status.
    assert_eq!(calls.len(), 4);
    assert_eq!(
        calls[1].1,
        json!({"assignableId": "I_7", "assigneeIds": ["U_ME"]})
    );
    assert_eq!(calls[2].0, take::ASSIGNEES);
    assert_eq!(calls[3].1, json!({"issueId": "I_7", "statusId": "S_DOING"}));
    let never = |_: &str, _: &Value| -> take::Result<Value> { Err("no call".into()) };
    let mut taken = task(8);
    taken.assignees = vec!["other".into()];
    assert!(
        take::take(&never, &[taken], ("o", "r"), 8)
            .unwrap_err()
            .contains("nothing was changed")
    );
    assert!(
        take::take(&never, &[], ("o", "r"), 9)
            .unwrap_err()
            .contains("not an open issue")
    );
}

#[test]
fn a_refs_line_of_the_author_keeps_only_that_issue_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("description.md");
    let agent = crate::ship::Contributor {
        issues: vec![910, 91],
        ..Default::default()
    };
    let task = crate::lanes::issue::Facts {
        kind: "Task".into(),
        open: true,
        ..Default::default()
    };
    // The description keeps only the known sections of the author's file.
    let shipped = |body: &str| {
        std::fs::write(&path, "## Why\nx\n").unwrap();
        let closes = |n| crate::planning::ship_issue::will_close(n, &task, body);
        crate::ship::close_issue(&path, Some(&agent), closes).unwrap();
        std::fs::read_to_string(&path).unwrap()
    };
    for body in [
        "## Why\nx\n\n## For AI\nRefs #910\n",
        "<!-- level: medium -->\nrefs #910\n\n## Why\nx\n",
        "## Why\nx\n\n## Issue\r\n Refs #910 \r\n",
    ] {
        assert_eq!(
            shipped(body),
            "## Why\nx\n\nRefs #910\nCloses #91\n",
            "{body}"
        );
    }
    for body in ["#910 stays open.", "Refs #910 and more", "See Refs #910"] {
        assert_eq!(
            shipped(body),
            "## Why\nx\n\nCloses #910\nCloses #91\n",
            "only a line of its own counts: {body}"
        );
    }
}

#[test]
fn ship_issue_closes_the_issue_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("body.md");
    std::fs::write(&path, "## Why\nx\n").unwrap();
    let agent = crate::ship::Contributor {
        issues: vec![1601],
        ..Default::default()
    };
    crate::ship::close_issue(&path, Some(&agent), |_| true).unwrap();
    crate::ship::close_issue(&path, Some(&agent), |_| true).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "## Why\nx\n\nCloses #1601\n"
    );
    let none = crate::ship::Contributor::default();
    crate::ship::close_issue(&path, Some(&none), |_| true).unwrap();
    crate::ship::close_issue(&path, None, |_| true).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "## Why\nx\n\nCloses #1601\n"
    );
}

#[test]
fn two_sessions_taking_at_once_leave_one_holder_and_the_other_undoes_its_assignment() {
    let calls = RefCell::new(Vec::<String>::new());
    let graphql = |query: &str, _: &Value| -> take::Result<Value> {
        calls.borrow_mut().push(query.to_owned());
        Ok(json!({"data": {
            "viewer": {"id": "U_ME", "login": "Anko59"},
            "repository": {
                "planningStatuses": {"nodes": [{"id": "S_DOING", "name": "In progress"}]},
                "issue": {"id": "I_7", "assignees": {"nodes": [{"login": "Anko59"}, {"login": "Smirkey"}]}}
            }
        }}))
    };
    let error = take::take(&graphql, &[task(7)], ("o", "r"), 7).unwrap_err();
    assert!(
        error.contains("taken at the same moment by Smirkey"),
        "{error}"
    );
    let calls = calls.into_inner();
    assert_eq!(calls.last().map(String::as_str), Some(take::UNASSIGN));
    assert!(
        !calls.iter().any(|q| q.contains("setIssueStatus")),
        "the status never moved"
    );
}

#[test]
fn a_type_without_a_parent_asks_for_the_types_alone() {
    let seen = RefCell::new(Vec::<(String, Value)>::new());
    let graphql = |query: &str, variables: &Value| -> link::Result<Value> {
        seen.borrow_mut()
            .push((query.to_owned(), variables.clone()));
        Ok(json!({"data": {"repository": {"issueTypes": {"nodes": [{"name": "Task"}]}}}}))
    };
    let task_only = link::Placement {
        kind: Some("Task".into()),
        parent: None,
        ..Default::default()
    };
    link::precheck(&graphql, ("o", "r"), &task_only).unwrap();
    let seen = seen.into_inner();
    assert_eq!(seen[0].0, link::CHECK_TYPES);
    assert!(
        seen[0].1.get("parent").is_none(),
        "no stand-in issue is looked up"
    );
}
