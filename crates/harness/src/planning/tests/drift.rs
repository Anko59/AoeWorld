use crate::{
    lanes::{Lane, issue::Facts},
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
    assert!(!ship_issue::finishes(&facts("", (5, 0))), "untyped epic");
}

#[test]
fn a_product_change_names_its_issue_or_says_why_not() {
    let refused = ship_issue::judge(Lane::Standard, None, None).unwrap_err();
    assert!(
        refused.contains("SHIP_ISSUE=N (or SHIP_ISSUE=none:<reason>)"),
        "{refused}"
    );
    assert!(
        ship_issue::judge(Lane::Standard, Some(7), None)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        ship_issue::judge(Lane::Standard, None, Some("tooling")).unwrap(),
        Some("No issue (SHIP_ISSUE=none): tooling".to_owned())
    );
    for lane in [Lane::Harness, Lane::Docs, Lane::AgentBump, Lane::BotBump] {
        assert!(ship_issue::judge(lane, None, None).unwrap().is_none());
    }
    let env = |text: &'static str| move |k: &str| (k == "SHIP_ISSUE").then(|| text.to_owned());
    let c = Contributor::from_env(env("none:  a\nreason ")).unwrap();
    assert_eq!((c.issue, c.no_issue.as_deref()), (None, Some("a reason")));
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
            "issue": {"id": "I_1", "state": *state.borrow(), "subIssues": {"nodes": [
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
fn a_story_with_an_open_child_is_left_alone() {
    let graphql = |query: &str, _: &Value| -> health::Result<Value> {
        assert!(query.contains("subIssues"), "no write: {query}");
        Ok(json!({"data": {"repository": {
            "planningStatuses": {"nodes": []},
            "issue": {"id": "I_1", "state": "OPEN", "subIssues": {"nodes": [
                {"number": 5, "title": "x", "state": "OPEN"}]}}
        }}}))
    };
    assert!(!health::finish(&graphql, ("o", "r"), &story(1, (1, 1))).unwrap());
}

#[test]
fn significant_words_ignore_short_words_and_stopwords() {
    let w = stale::words("Make the Roadmap tree: with an ADR");
    assert_eq!(w.into_iter().collect::<Vec<_>>(), vec!["roadmap", "tree"]);
}

fn answer(refs: &[(u64, &str, Option<&str>)], hits: &[(u64, &str)], body: &str) -> Value {
    let timeline: Vec<Value> = refs
        .iter()
        .map(|(n, t, at)| json!({"source": {"number": n, "title": t, "mergedAt": at}}))
        .collect();
    let search: Vec<Value> = hits
        .iter()
        .map(|(n, t)| json!({"number": n, "title": t, "mergedAt": "2026-12-05T00:00:00Z"}))
        .collect();
    json!({"data": {"repository": {
        "i0": {"body": body, "timelineItems": {"nodes": timeline}}
    }, "s0": {"nodes": search}}})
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
fn merged_work_that_mentions_or_resembles_the_issue_stops_a_take() {
    let reply = answer(
        &[
            (40, "Roadmap goes", Some("2026-12-04T00:00:00Z")),
            (41, "Open one", None),
        ],
        &[
            (42, "planning: roadmap files leave git"),
            (43, "unrelated roadmap thing"),
        ],
        "",
    );
    let (result, calls) = run(reply, None);
    let error = result.unwrap_err();
    assert!(
        error.contains("#40 Roadmap goes (merged 2026-12-04"),
        "{error}"
    );
    assert!(error.contains("#42") && !error.contains("#41") && !error.contains("#43"));
    assert!(error.contains("STILL_NEEDED='<what is left>'"));
    assert_eq!(calls.len(), 1, "one request");
    assert!(calls[0].1["q0"].as_str().unwrap().contains("is:merged"));
    // `search` is a root field, never inside `repository`.
    let q = &calls[0].0;
    assert!(q.find("s0: search").unwrap() > q.find("i0: issue").unwrap());
    assert!(q[q.find("s0: search").unwrap()..].matches('}').count() >= 2);
    assert!(q.contains("last: 100"));
    let depth = q[..q.find("s0: search").unwrap()]
        .chars()
        .fold(0i32, |d, c| d + i32::from(c == '{') - i32::from(c == '}'));
    assert_eq!(depth, 1, "only the query's own brace is open at the search");
}

#[test]
fn still_needed_posts_its_text_and_proceeds_and_a_clean_issue_makes_no_comment() {
    let reply = answer(
        &[(40, "Roadmap goes", Some("2026-12-04T00:00:00Z"))],
        &[],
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
    let (result, calls) = run(answer(&[], &[], ""), Some("anything"));
    assert!(result.is_ok() && calls.len() == 1);
    let (result, _) = run(answer(&[], &[], "see merged in #12: check the ask"), None);
    assert!(result.unwrap_err().contains("merged in #N: check"));
}

#[test]
fn a_task_is_checked_with_its_parent_story_in_the_same_request() {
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
            "i1": {"body": "", "timelineItems": {"nodes": [
                {"source": {"number": 50, "title": "x", "mergedAt": "2026-12-06T00:00:00Z"}}]}}
        }}}))
    };
    let error = stale::guard(&graphql, &tree, ("o", "r"), (9, "duel"), None).unwrap_err();
    assert!(
        error.contains("#50") && error.contains("about #4"),
        "{error}"
    );
    assert!(seen.borrow().contains("i1: issue") && seen.borrow().contains("s1: search"));
}

#[test]
fn the_ship_issue_rule_exempts_reverts_and_refuses_an_unknown_lane() {
    use ship_issue::require;
    let std = || Ok(Lane::Standard);
    assert!(
        require(true, std(), None, None).unwrap().is_empty(),
        "revert branch"
    );
    assert!(require(false, std(), None, None).is_err());
    assert!(
        require(false, Ok(Lane::Docs), None, None)
            .unwrap()
            .is_empty()
    );
    assert!(
        require(false, Err("git".into()), None, None)
            .unwrap_err()
            .contains("lane is unknown")
    );
    assert_eq!(require(false, std(), None, Some("x")).unwrap().len(), 1);
    assert!(require(false, std(), Some(3), None).unwrap().is_empty());
}
