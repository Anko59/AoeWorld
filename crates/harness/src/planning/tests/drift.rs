use crate::{
    lanes::issue::Facts,
    planning::{health, ship_issue, stale, tree::Issue},
    ship::Contributor,
};
use serde_json::{Value, json};
use std::cell::RefCell;

fn issue(number: u64, kind: &str, title: &str) -> Issue {
    Issue {
        id: format!("I_{number}"),
        number,
        title: title.into(),
        kind: kind.into(),
        created: "2026-12-01T10:00:00Z".into(),
        ..Default::default()
    }
}

#[test]
fn only_finished_issues_are_closed_by_the_merge() {
    let facts = |kind: &str, children: (u64, u64)| Facts {
        kind: kind.into(),
        children,
        ..Facts::default()
    };
    assert!(ship_issue::finishes(&facts("Task", (0, 0))));
    assert!(ship_issue::finishes(&facts("Bug", (0, 0))));
    assert!(ship_issue::finishes(&facts("Story", (0, 0))));
    assert!(ship_issue::finishes(&facts("Story", (3, 3))));
    assert!(!ship_issue::finishes(&facts("Story", (3, 2))));
    assert!(!ship_issue::finishes(&facts("Goal", (0, 0))));
    for kind in ["Task", "Bug", "Story"] {
        let left = Facts {
            open_boxes: true,
            ..facts(kind, (3, 3))
        };
        assert!(!ship_issue::finishes(&left), "{kind}: an unticked box");
    }
    assert!(!ship_issue::finishes(&facts("", (5, 0))), "untyped epic");
}

#[test]
fn game_code_names_its_issue_and_only_other_changes_may_waive_it() {
    let game = Some("crates/simulation/src/game_movement.rs");
    let refused = ship_issue::judge(false, game, None, None).unwrap_err();
    assert!(
        refused.contains("game_movement.rs") && refused.contains("SHIP_ISSUE=N"),
        "{refused}"
    );
    let waived = ship_issue::judge(false, game, None, Some("perf experiment")).unwrap_err();
    assert!(waived.contains("SHIP_ISSUE=none is refused"), "{waived}");
    assert!(
        ship_issue::judge(false, game, Some(7), None)
            .unwrap()
            .is_empty()
    );
    assert!(
        ship_issue::judge(true, game, None, None)
            .unwrap()
            .is_empty(),
        "revert"
    );
    assert!(
        ship_issue::judge(false, None, None, None)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        ship_issue::judge(false, None, None, Some("tooling")).unwrap(),
        vec!["No issue (SHIP_ISSUE=none): tooling".to_owned()]
    );
    let env = |text: &'static str| move |k: &str| (k == "SHIP_ISSUE").then(|| text.to_owned());
    let c = Contributor::from_env(env("none:  a\nreason ")).unwrap();
    assert_eq!(
        (c.issues, c.no_issue.as_deref()),
        (Vec::<u64>::new(), Some("a reason"))
    );
    assert!(Contributor::from_env(env("none:")).is_err());
}

fn story(number: u64, children: (u64, u64)) -> Issue {
    Issue {
        children,
        ..issue(number, "Story", "Story")
    }
}

#[test]
fn a_story_with_every_child_closed_is_finished_once() {
    let tree = [story(1, (2, 2)), story(2, (2, 1)), story(3, (0, 0))];
    assert_eq!(health::finished(&tree).len(), 1);
    let calls = RefCell::new(Vec::<String>::new());
    let state = RefCell::new("OPEN");
    let graphql = |query: &str, _: &Value| -> health::Result<Value> {
        calls.borrow_mut().push(query.to_owned());
        if query.contains("closeIssue") {
            *state.borrow_mut() = "CLOSED";
        }
        Ok(json!({"data": {"repository": {
            "planningStatuses": {"nodes": [{"id": "S_DONE", "name": "Done"}]},
            "issue": {"id": "I_1", "state": *state.borrow(), "body": "- [x] One", "subIssues": {"nodes": [
                {"number": 5, "title": "One @x", "state": "CLOSED"},
                {"number": 6, "title": "Two", "state": "CLOSED"}]}}
        }}}))
    };
    assert!(health::finish(&graphql, ("o", "r"), &tree[0]).unwrap());
    let seen = calls.borrow().clone();
    assert!(seen[1].contains("setIssueStatus") && seen[2].contains("closeIssue"));
    assert!(seen[3].contains("addComment"));
    // The rerun finds it closed and writes nothing.
    assert!(!health::finish(&graphql, ("o", "r"), &tree[0]).unwrap());
    assert_eq!(calls.borrow().len(), 5);
}

#[test]
fn a_story_whose_plan_has_an_unticked_task_is_never_closed() {
    // #2316: the only filed Task merged, half of the plan had never been filed.
    let body = "The ask.\n\n## Tasks\n\n- [x] One (#5)\n- [ ] Two · Test: t\n";
    let node = json!({"number": 1, "body": body, "issueType": {"name": "Story"},
        "subIssuesSummary": {"total": 1, "completed": 1}});
    let read = crate::planning::tree::issue(&node);
    assert!(read.open_boxes && health::finished(&[read]).is_empty());
    // A box added after the tree was read counts too.
    let graphql = |query: &str, _: &Value| -> health::Result<Value> {
        assert!(query.contains("subIssues"), "no write: {query}");
        Ok(json!({"data": {"repository": {
            "planningStatuses": {"nodes": [{"id": "S_DONE", "name": "Done"}]},
            "issue": {"id": "I_1", "state": "OPEN", "body": body, "subIssues": {"nodes": [
                {"number": 5, "title": "One", "state": "CLOSED"}]}}
        }}}))
    };
    assert!(!health::finish(&graphql, ("o", "r"), &story(1, (1, 1))).unwrap());
}

#[test]
fn a_story_with_an_open_child_is_left_alone() {
    let graphql = |query: &str, _: &Value| -> health::Result<Value> {
        assert!(query.contains("subIssues"), "no write: {query}");
        Ok(json!({"data": {"repository": {
            "planningStatuses": {"nodes": []},
            "issue": {"id": "I_1", "state": "OPEN", "body": "", "subIssues": {"nodes": [
                {"number": 5, "title": "x", "state": "OPEN"}]}}
        }}}))
    };
    assert!(!health::finish(&graphql, ("o", "r"), &story(1, (1, 1))).unwrap());
}

#[test]
fn a_pull_request_is_shipped_for_an_issue_only_on_its_own_closes_or_refs_line() {
    assert!(stale::shipped_for("text\n\nCloses #9", 9));
    assert!(stale::shipped_for("Refs #9\n", 9));
    assert!(stale::shipped_for("fixes #9", 9));
    assert!(!stale::shipped_for("Closes #97", 9), "another number");
    assert!(
        !stale::shipped_for("Story #9 continues the agenda", 9),
        "a mention"
    );
    assert!(
        !stale::shipped_for("Closes #9 and #10", 9),
        "prose after it"
    );
}

fn answer(refs: &[(u64, &str, Option<&str>, &str)], body: &str) -> Value {
    let timeline: Vec<Value> = refs
        .iter()
        .map(
            |(n, t, at, b)| json!({"source": {"number": n, "title": t, "mergedAt": at, "body": b}}),
        )
        .collect();
    json!({"data": {"repository": {
        "i0": {"body": body, "timelineItems": {"nodes": timeline}}
    }}})
}

fn run(reply: Value, still: Option<&str>) -> (Result<(), String>, Vec<(String, Value)>) {
    let calls = RefCell::new(Vec::new());
    let graphql = |query: &str, variables: &Value| -> stale::Result<Value> {
        calls
            .borrow_mut()
            .push((query.to_owned(), variables.clone()));
        Ok(reply.clone())
    };
    let tree = [issue(9, "Task", "Delete the roadmap files from git")];
    let result = stale::guard(&graphql, &tree, ("o", "r"), (9, "take"), still);
    (result, calls.into_inner())
}

#[test]
fn merged_work_shipped_for_the_issue_stops_a_take_and_a_mere_mention_does_not() {
    let reply = answer(
        &[
            (
                40,
                "Roadmap goes",
                Some("2026-12-04T00:00:00Z"),
                "Why.\n\nCloses #9",
            ),
            (41, "Open one", None, "Closes #9"),
            (
                42,
                "Agenda dozing",
                Some("2026-12-04T00:00:00Z"),
                "Follows #9's plan.\n\nRefs #1586",
            ),
        ],
        "",
    );
    let (result, calls) = run(reply, None);
    let error = result.unwrap_err();
    assert!(
        error.contains("#40 Roadmap goes (merged 2026-12-04"),
        "{error}"
    );
    assert!(!error.contains("#41") && !error.contains("#42"), "{error}");
    assert!(error.contains("STILL_NEEDED='<what is left>'"));
    assert_eq!(calls.len(), 1, "one request");
    assert!(!calls[0].0.contains("search"), "no title search");
    assert!(calls[0].0.contains("last: 100") && calls[0].0.contains("body"));
}

#[test]
fn still_needed_posts_its_text_and_proceeds_and_a_clean_issue_makes_no_comment() {
    let reply = answer(
        &[(
            40,
            "Roadmap goes",
            Some("2026-12-04T00:00:00Z"),
            "Closes #9",
        )],
        "",
    );
    let (result, calls) = run(reply, Some("the gate is missing"));
    assert!(result.is_ok());
    assert_eq!(calls.len(), 2);
    assert!(calls[1].0.contains("addComment"));
    assert!(
        calls[1].1["body"]
            .as_str()
            .unwrap()
            .contains("the gate is missing")
    );
    assert_eq!(calls[1].1["subjectId"], "I_9");
    let (result, calls) = run(answer(&[], ""), Some("anything"));
    assert!(result.is_ok() && calls.len() == 1);
    let (result, _) = run(answer(&[], "see merged in #12: check the ask"), None);
    assert!(result.unwrap_err().contains("merged in #N: check"));
}

#[test]
fn a_task_is_not_stale_for_work_shipped_for_its_story_or_a_sibling() {
    let mut task = issue(9, "Task", "Delete the roadmap files");
    task.parent = Some(4);
    let tree = [
        task,
        issue(4, "Story", "Roadmap files leave the repository"),
    ];
    let seen = RefCell::new(String::new());
    let graphql = |query: &str, _: &Value| -> stale::Result<Value> {
        *seen.borrow_mut() = query.to_owned();
        Ok(json!({"data": {"repository": {
            "i0": {"body": "", "timelineItems": {"nodes": [
                {"source": {"number": 50, "title": "x", "mergedAt": "2026-12-06T00:00:00Z", "body": "Closes #8\nRefs #4"}}]}}
        }}}))
    };
    assert!(stale::guard(&graphql, &tree, ("o", "r"), (9, "duel"), None).is_ok());
    assert!(
        !seen.borrow().contains("i1: issue"),
        "the Story is not read"
    );
}

#[test]
fn make_next_reports_work_shipped_for_a_candidate_and_passes_a_clean_one() {
    let tree = [issue(9, "Task", "Delete the roadmap files from git")];
    let shipped = |_: &str, _: &Value| -> stale::Result<Value> {
        Ok(answer(
            &[(
                40,
                "Roadmap goes",
                Some("2026-12-04T00:00:00Z"),
                "Closes #9",
            )],
            "",
        ))
    };
    let found = stale::findings(&shipped, &tree, ("o", "r"), 9).unwrap();
    assert!(found.is_some_and(|text| text.contains("#40")));
    let clean = |_: &str, _: &Value| -> stale::Result<Value> { Ok(answer(&[], "")) };
    assert_eq!(stale::findings(&clean, &tree, ("o", "r"), 9).unwrap(), None);
}

#[test]
fn the_planning_guide_lists_every_area_source_and_priority_value() {
    let guide = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/planning.md"),
    )
    .unwrap();
    for (name, _, options) in crate::planning::setup::FIELDS {
        if ["Area", "Source", "Priority"].contains(&name) {
            for option in options {
                assert!(
                    guide.contains(option),
                    "docs/planning.md omits {name} {option}"
                );
            }
        }
    }
}

#[test]
fn the_ship_says_first_which_issue_the_merge_will_close() {
    let task = Facts {
        kind: "Task".into(),
        open: true,
        ..Facts::default()
    };
    let said = ship_issue::warning(910, &task, "## Why\n#910 stays open").unwrap();
    assert!(said.contains("will close #910"), "{said}");
    assert!(said.contains("`Refs #910`"), "{said}");
    assert_eq!(
        ship_issue::warning(910, &task, "x\r\n Refs #910 \r\n"),
        None
    );
    let left = Facts {
        open_boxes: true,
        ..task
    };
    assert_eq!(ship_issue::warning(910, &left, ""), None);
}

#[test]
fn ship_issue_must_name_an_open_issue() {
    let open = Facts {
        open: true,
        ..Facts::default()
    };
    assert_eq!(ship_issue::named(7, Ok(open.clone())), Ok(open));
    let closed = ship_issue::named(7, Ok(Facts::default())).unwrap_err();
    assert!(closed.contains("closed issue"), "{closed}");
    let missing =
        ship_issue::named(999_999, Err("issue #999999 was not found".into())).unwrap_err();
    assert!(missing.contains("not a readable issue"), "{missing}");
}

#[test]
fn free_text_can_reference_an_issue_but_cannot_finish_it() {
    let text = "Fixes #23, CLOSED: me/project#34.\n- resolve https://github.com/me/project/issues/56\nFix a bug in #67, fix #fff, #89";
    assert_eq!(
        ship_issue::references(text),
        "See #23, See: me/project#34.\n- See https://github.com/me/project/issues/56\nFix a bug in #67, fix #fff, #89"
    );
}
