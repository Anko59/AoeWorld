use super::{create, story, template};
use crate::planning::tree::Issue;
use serde_json::{Value, json};

fn story_issue(kind: &str) -> story::Story {
    let mut issue = Issue {
        number: 1601,
        title: "Armies cross rivers without queueing!".into(),
        url: "https://github.com/o/r/issues/1601".into(),
        kind: kind.into(),
        parent: Some(1600),
        ..Default::default()
    };
    issue.fields.insert("Size".into(), "L".into());
    story::Story {
        issue,
        body: "Armies should\nflow over bridges.".into(),
        open: true,
        goal: Some((1600, "Movement at scale".into())),
    }
}

#[test]
fn the_template_is_filled_with_the_storys_words() {
    let template = include_str!("../../../../../docs/plans/TEMPLATE.md");
    let (file, text) = create(&story_issue("Story"), template, "2026-12-09").unwrap();
    assert_eq!(file, "1601-armies-cross-rivers-without-queueing.md");
    assert!(text.starts_with("# Plan: Armies cross rivers without queueing!\n"));
    assert!(text.contains("Story: [#1601](https://github.com/o/r/issues/1601)"));
    assert!(text.contains("Goal: [#1600](https://github.com/o/r/issues/1600) Movement at scale"));
    assert!(text.contains("Size: L · Drafted 2026-12-09"));
    assert!(text.contains("> Armies should\n> flow over bridges."));
    assert!(!text.contains("{{"), "{text}");
}

#[test]
fn only_an_open_story_has_a_plan() {
    let template = "x";
    let err = create(&story_issue("Task"), template, "d").unwrap_err();
    assert!(err.contains("#1601 is Task, not a Story"), "{err}");
    let err = create(&story_issue(""), template, "d").unwrap_err();
    assert!(err.contains("an issue with no type"), "{err}");
    let mut closed = story_issue("Story");
    closed.open = false;
    assert!(
        create(&closed, template, "d")
            .unwrap_err()
            .contains("closed")
    );
}

#[test]
fn a_story_is_read_in_one_query() {
    let answer = json!({"data": {"repository": {"issue": {
        "number": 7, "title": "T", "body": "B", "url": "https://github.com/o/r/issues/7",
        "state": "OPEN", "issueType": {"name": "Story"}, "parent": {"number": 3, "title": "G"},
        "issueFieldValues": {"nodes": [{"__typename": "IssueFieldSingleSelectValue", "name": "M", "field": {"name": "Size"}}]}
    }}}});
    let calls = std::cell::Cell::new(0);
    let graphql = |_: &str, vars: &Value| {
        calls.set(calls.get() + 1);
        assert_eq!(vars["number"], 7);
        Ok(answer.clone())
    };
    let story = story::read(&graphql, ("o", "r"), 7).unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(story.goal, Some((3, "G".into())));
    assert_eq!(story.issue.fields["Size"], "M");
    assert!(story.refusal().is_none());
    let missing = |_: &str, _: &Value| Ok(json!({"data": {"repository": {"issue": null}}}));
    assert!(
        story::read(&missing, ("o", "r"), 9)
            .unwrap_err()
            .contains("not found")
    );
}

#[test]
fn a_file_name_is_a_few_words() {
    assert_eq!(template::slug("!!!"), "plan");
    assert_eq!(
        template::slug("One two three four five six seven"),
        "one-two-three-four-five-six"
    );
}
