use crate::planning::{link, story};
use serde_json::{Value, json};
use std::cell::RefCell;

const DOC: &str = "Farms refill on their own\nparent: #1585\narea: economy\nsource: playtest\npriority: P1\n\nThe owner's words.\n";

#[test]
fn a_story_document_becomes_a_typed_backlog_make_issue_document() {
    let doc = story::document(DOC).unwrap();
    assert!(
        doc.starts_with("Farms refill on their own\ntype: Story\nstatus: Backlog\nparent: #1585\n")
    );
    let (rest, placement) = link::split(&doc).unwrap();
    assert_eq!(rest, "Farms refill on their own\n\nThe owner's words.\n");
    assert_eq!(placement.kind.as_deref(), Some("Story"));
    assert_eq!(placement.parent, Some(1585));
    assert_eq!(placement.status.as_deref(), Some("Backlog"));
    assert_eq!(
        placement.fields,
        [
            ("Area".to_owned(), "economy".to_owned()),
            ("Source".to_owned(), "playtest".to_owned()),
            ("Priority".to_owned(), "P1".to_owned())
        ]
    );
}

#[test]
fn a_story_needs_a_parent_an_area_and_a_source_and_is_never_another_type() {
    assert!(
        story::document("T\narea: ai\nsource: agent\n\nB")
            .unwrap_err()
            .contains("parent")
    );
    assert!(
        story::document("T\nparent: #1\nsource: agent\n\nB")
            .unwrap_err()
            .contains("area")
    );
    assert!(
        story::document("T\nparent: #1\narea: ai\n\nB")
            .unwrap_err()
            .contains("source")
    );
    assert!(story::document("T\ntype: Task\nparent: #1\narea: ai\nsource: agent\n\nB").is_err());
    assert!(story::document("Title only").is_err());
    assert!(link::split("T\narea: ai\narea: map\n\nB").is_err());
    assert!(link::split("T\nstatus: Done\n\nB").is_err());
}

fn ids(parent_kind: &str, status: &str) -> Value {
    json!({"data": {"repository": {
        "issueTypes": {"nodes": [{"id": "T_STORY", "name": "Story"}]},
        "issueFields": {"nodes": [
            {"id": "F_AREA", "name": "Area", "options": [{"id": "O_ECO", "name": "economy"}]},
            {"id": "F_SRC", "name": "Source", "options": [{"id": "O_PLAY", "name": "playtest"}]},
            {"id": "F_PRI", "name": "Priority", "options": [{"id": "O_P1", "name": "P1"}]}
        ]},
        "planningStatuses": {"nodes": [{"id": "S_BACKLOG", "name": "Backlog"}]},
        "issue": {"id": "I_NEW", "status": status.is_empty().then_some(Value::Null).unwrap_or(json!({"name": status}))},
        "parent": {"id": "I_GOAL", "issueType": {"name": parent_kind}}
    }}})
}

fn placement() -> link::Placement {
    link::split(&story::document(DOC).unwrap()).unwrap().1
}

#[test]
fn placing_a_story_sets_type_fields_and_backlog_then_hangs_it_under_the_goal() {
    let calls = link::mutations(&ids("Goal", ""), &placement()).unwrap();
    let names: Vec<&str> = calls
        .iter()
        .map(|c| {
            c.0.split(['(', ' '])
                .find(|w| w.starts_with(['u', 's', 'a']))
                .unwrap_or("")
        })
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(calls[0].0.contains("updateIssueIssueType"));
    assert!(calls[1].0.contains("setIssueFieldValue"));
    assert_eq!(
        calls[1].1["issueFields"],
        json!([
            {"fieldId": "F_AREA", "singleSelectOptionId": "O_ECO"},
            {"fieldId": "F_SRC", "singleSelectOptionId": "O_PLAY"},
            {"fieldId": "F_PRI", "singleSelectOptionId": "O_P1"}
        ])
    );
    assert!(calls[2].0.contains("setIssueStatus"));
    assert_eq!(
        calls[2].1,
        json!({"issueId": "I_NEW", "statusId": "S_BACKLOG"})
    );
    assert!(calls[3].0.contains("addSubIssue"));
}

#[test]
fn a_story_that_has_a_status_keeps_it_when_the_document_is_filed_again() {
    let calls = link::mutations(&ids("Goal", "In progress"), &placement()).unwrap();
    assert!(!calls.iter().any(|c| c.0.contains("setIssueStatus")));
}

#[test]
fn a_parent_that_is_not_a_goal_or_an_unknown_option_is_refused_before_anything_opens() {
    let calls = RefCell::new(0);
    let graphql = |_: &str, _: &Value| -> link::Result<Value> {
        *calls.borrow_mut() += 1;
        Ok(ids("Story", ""))
    };
    let error = link::precheck(&graphql, ("o", "r"), &placement()).unwrap_err();
    assert!(error.contains("Story cannot hang under a Story"), "{error}");
    assert_eq!(*calls.borrow(), 1, "one query");
    let mut bad = placement();
    bad.fields[0].1 = "cooking".into();
    let graphql = |_: &str, _: &Value| -> link::Result<Value> { Ok(ids("Goal", "")) };
    let error = link::precheck(&graphql, ("o", "r"), &bad).unwrap_err();
    assert!(
        error.contains("Area: cooking is not one of economy"),
        "{error}"
    );
    assert!(link::precheck(&graphql, ("o", "r"), &placement()).is_ok());
}

#[test]
fn an_agent_cannot_set_the_sources_that_pick_the_follow_up_lane() {
    for source in ["review-finding", "nightly"] {
        let error = link::split(&format!("T\nsource: {source}\n\nB")).unwrap_err();
        assert!(error.contains("not by the document"), "{error}");
    }
    assert!(link::split("T\nsource: agent\n\nB").is_ok());
}
