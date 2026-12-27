use super::{body, check, conform, create, hold, review, story};
use crate::planning::tree::Issue;
use crate::review::plans::{LENSES, Lens, Verdict};
use serde_json::{Value, json};
use std::cell::RefCell;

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

fn template() -> &'static str {
    include_str!("../../../../../docs/plans/TEMPLATE.md")
}

#[test]
fn the_plan_is_written_into_the_body_and_never_over_another() {
    let new = create(&story_issue("Story"), None, template(), "2026-12-09", false).unwrap();
    assert!(new.starts_with(
        "Armies should\nflow over bridges.\n\n## Plan\n\n<!-- plan:start -->\nStory: [#1601]"
    ));
    assert!(new.ends_with("<!-- plan:end -->\n"), "{new}");
    assert!(new.contains("Goal: [#1600](https://github.com/o/r/issues/1600) Movement at scale"));
    assert!(new.contains("Size: L · Drafted 2026-12-09"));
    assert!(new.contains("> Armies should\n> flow over bridges."));
    assert!(!new.contains("{{"), "{new}");
    let mut planned = story_issue("Story");
    planned.body = new;
    let err = create(&planned, None, template(), "d", false).unwrap_err();
    assert!(err.contains("already has a plan"), "{err}");
    // PLAN_REPLACE needs the replacement text.
    assert!(create(&planned, None, template(), "d", true).is_err());
    let again = create(&planned, Some("# mine"), template(), "d", true).unwrap();
    assert_eq!(body::extract(&again).as_deref(), Some("# mine"));
    assert_eq!(body::without(&again), "Armies should\nflow over bridges.");
    assert_eq!(again.matches("## Plan").count(), 1);
    // An agent's text goes in a Story that has none.
    let text = create(&story_issue("Story"), Some("plan text"), "x", "d", false).unwrap();
    assert_eq!(body::extract(&text).as_deref(), Some("plan text"));
}

#[test]
fn a_plan_hash_follows_its_text_only() {
    assert_eq!(body::hash("a\n"), body::hash("a"));
    assert_eq!(body::hash("a\r\nb"), body::hash("a\nb"));
    assert_ne!(body::hash("a"), body::hash("b"));
    assert_eq!(
        body::hash("- [x] One"),
        body::hash("- [ ] One"),
        "a ticked Task"
    );
    assert_eq!(body::extract("no plan here"), None);
}

#[test]
fn only_an_open_story_has_a_plan() {
    let err = create(&story_issue("Task"), None, "x", "d", false).unwrap_err();
    assert!(err.contains("#1601 is Task, not a Story"), "{err}");
    let err = create(&story_issue(""), None, "x", "d", false).unwrap_err();
    assert!(err.contains("an issue with no type"), "{err}");
    let mut closed = story_issue("Story");
    closed.open = false;
    assert!(
        create(&closed, None, "x", "d", false)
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

fn filled() -> String {
    body::extract(&create(&story_issue("Story"), None, template(), "2026-12-09", false).unwrap())
        .unwrap()
}

#[test]
fn an_unfilled_plan_fails_the_check_and_a_filled_one_passes() {
    let problems = check::check(&filled());
    assert!(
        problems
            .iter()
            .any(|p| p.contains("`## What the owner will notice` is empty")),
        "{problems:?}"
    );
    assert!(
        problems.iter().any(|p| p.contains("template's example")),
        "{problems:?}"
    );
    let plan = "# Plan: x\n\n## The owner's words\n> w\n\n## What the owner will notice\nA.\n\n## Success measure\nB.\n\n## Design\nC.\n\n## Alternatives rejected\nD.\n\n## Risks\nE.\n\n## Tasks\n- [ ] one (S) · Test: one_test fails now\n\n## Out of scope\nF.\n";
    assert!(check::check(plan).is_empty(), "{:?}", check::check(plan));
    let long = format!("{plan}{}", "line\n".repeat(150));
    assert!(check::check(&long)[0].contains("at most 150"));
}

#[test]
fn a_decision_section_is_dated_and_named() {
    let plan = "## Decision 2026-12-09: One agenda\nx\n\n## Decision soon\ny\n";
    let problems = check::check(plan);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("`## Decision soon` is not")),
        "{problems:?}"
    );
    assert!(
        !problems.iter().any(|p| p.contains("One agenda")),
        "{problems:?}"
    );
}

fn issue(number: u64, kind: &str, labels: &[&str], size: &str, parent: Option<u64>) -> Issue {
    let mut i = Issue {
        number,
        kind: kind.into(),
        parent,
        labels: labels.iter().map(|l| (*l).to_owned()).collect(),
        ..Default::default()
    };
    if !size.is_empty() {
        i.fields.insert("Size".into(), size.into());
    }
    i
}

#[test]
fn tasks_wait_for_a_big_storys_plan_and_never_pass_a_veto() {
    let tree = |labels: &[&str], size: &str| {
        vec![
            issue(10, "Story", labels, size, None),
            issue(11, "Task", &[], "", Some(10)),
        ]
    };
    let held = |t: &[Issue]| hold::hold(&t[1], t);
    assert!(
        held(&tree(&[], "M"))
            .unwrap()
            .contains("plan has not passed")
    );
    assert!(held(&tree(&[], "L")).is_some());
    assert!(held(&tree(&["plan-passed"], "M")).is_none());
    let mut research = tree(&[], "L");
    research[1].kind = "Experiment".into();
    assert!(held(&research).is_none(), "an Experiment needs no plan");
    assert!(held(&tree(&[], "S")).is_none());
    assert!(held(&tree(&[], "")).is_none());
    assert!(
        held(&tree(&["plan-passed", "plan-vetoed"], "S"))
            .unwrap()
            .contains("vetoed")
    );
    let goal = vec![
        issue(10, "Goal", &["plan-vetoed"], "L", None),
        issue(11, "Task", &[], "", Some(10)),
    ];
    assert!(hold::hold(&goal[1], &goal).is_none());
}

fn verdict(grades: [u8; 3], failures: &[&str]) -> Verdict {
    Verdict {
        lenses: LENSES
            .iter()
            .zip(grades)
            .map(|(n, g)| Lens {
                name: n,
                written: g,
                grade: g,
                summary: "s".into(),
            })
            .collect(),
        failures: failures.iter().map(|f| (*f).to_owned()).collect(),
        runtime: "claude".into(),
        model: "m".into(),
        ..Default::default()
    }
}

#[test]
fn a_pass_comments_then_labels_and_a_fail_only_comments() {
    let calls = RefCell::new(Vec::<(Vec<String>, Option<String>)>::new());
    let gh = |args: &[&str], input: Option<&str>| {
        calls.borrow_mut().push((
            args.iter().map(|a| (*a).to_owned()).collect(),
            input.map(str::to_owned),
        ));
        Ok(String::new())
    };
    review::publish(&gh, 7, "plan", &verdict([9, 9, 8], &[]), false).unwrap();
    let seen = calls.borrow().clone();
    assert_eq!(seen[0].0[..3], ["issue", "comment", "7"]);
    let body = seen[0].1.clone().unwrap();
    assert!(
        body.contains("PASS")
            && body.contains("<!-- aoe-plan-review: ")
            && body.contains("plan-vetoed"),
        "{body}"
    );
    assert_eq!(seen[1].0[..3], ["label", "create", "plan-passed"]);
    assert_eq!(
        seen[2].0,
        ["issue", "edit", "7", "--add-label", "plan-passed"]
    );
    calls.borrow_mut().clear();
    review::publish(&gh, 7, "plan", &verdict([9, 7, 9], &[]), true).unwrap();
    let seen = calls.borrow().clone();
    assert!(seen[0].1.clone().unwrap().contains("FAIL"));
    assert_eq!(
        seen[1].0,
        ["issue", "edit", "7", "--remove-label", "plan-passed"]
    );
    assert_eq!(seen.len(), 2);
}

#[test]
fn an_incomplete_review_never_passes() {
    assert!(!verdict([10, 10, 10], &["round 1, x: down"]).passes());
    assert!(verdict([8, 8, 8], &[]).passes());
}

fn story(number: u64, kind: &str, labels: &[&str]) -> super::story::Story {
    super::story::Story {
        issue: issue(number, kind, labels, "M", None),
        body: String::new(),
        open: true,
        goal: None,
    }
}

#[test]
fn a_review_starts_only_for_a_ready_plan_of_a_live_story() {
    let ok = "## The owner's words\n> w\n\n## What the owner will notice\nA.\n\n## Success measure\nB.\n\n## Design\nC.\n\n## Alternatives rejected\nD.\n\n## Risks\nE.\n\n## Tasks\n- [ ] one (S) · Test: one_test fails now\n\n## Out of scope\nF.\n";
    let with = |kind: &str, labels: &[&str], plan: &str| {
        let mut s = story(7, kind, labels);
        s.body = body::embed("Words.", plan);
        s
    };
    assert_eq!(
        review::prepare(&with("Story", &[], ok)).unwrap().trim(),
        ok.trim()
    );
    assert!(
        review::prepare(&with("Task", &[], ok))
            .unwrap_err()
            .contains("not a Story")
    );
    assert!(
        review::prepare(&with("Story", &["plan-vetoed"], ok))
            .unwrap_err()
            .contains("vetoed")
    );
    assert!(
        review::prepare(&with("Story", &[], "# x"))
            .unwrap_err()
            .contains("not ready")
    );
    assert!(
        review::prepare(&story(7, "Story", &[]))
            .unwrap_err()
            .contains("has no plan")
    );
    // A failing re-review of a Story with no label has nothing to remove.
    let calls = RefCell::new(0);
    let gh = |_: &[&str], _: Option<&str>| {
        *calls.borrow_mut() += 1;
        Ok(String::new())
    };
    review::publish(&gh, 7, "p", &verdict([9, 7, 9], &[]), false).unwrap();
    assert_eq!(*calls.borrow(), 1);
    // A failed removal is an error: the Tasks must not stay ready unnoticed.
    let fail = |a: &[&str], _: Option<&str>| {
        if a.contains(&"--remove-label") {
            Err("boom".to_owned())
        } else {
            Ok(String::new())
        }
    };
    assert!(review::publish(&fail, 7, "p", &verdict([9, 7, 9], &[]), true).is_err());
}

fn story_done(number: u64, total: u64, completed: u64, labels: &[&str]) -> Issue {
    Issue {
        number,
        kind: "Story".into(),
        children: (total, completed),
        labels: labels.iter().map(|l| (*l).to_owned()).collect(),
        ..Default::default()
    }
}

#[test]
fn a_task_finds_its_story_and_a_story_is_due_when_every_task_is_done() {
    let issues = vec![
        story_done(10, 3, 3, &[]),
        story_done(11, 3, 2, &[]),
        story_done(12, 2, 2, &["success-check"]),
        story_done(13, 0, 0, &[]),
        Issue {
            number: 20,
            kind: "Task".into(),
            parent: Some(10),
            ..Default::default()
        },
        Issue {
            number: 21,
            kind: "Task".into(),
            parent: Some(99),
            ..Default::default()
        },
    ];
    assert_eq!(conform::story_of(&issues, 20), Some(10));
    assert_eq!(conform::story_of(&issues, 21), None);
    assert_eq!(conform::story_of(&issues, 7), None);
    let due: Vec<u64> = conform::due(&issues).iter().map(|i| i.number).collect();
    assert_eq!(due, [10]);
}

#[test]
fn the_success_measure_is_restated_once_and_marked() {
    let issues = vec![story_done(10, 3, 3, &[]), story_done(14, 1, 1, &[])];
    let plan =
        "## Success measure\n<!-- hint -->\nRow `late_game` at 1.5 ticks/s.\n\n## Design\nx\n";
    let plan_of = |n: u64| (n == 10).then(|| plan.to_owned());
    let calls = RefCell::new(Vec::<Vec<String>>::new());
    let bodies = RefCell::new(Vec::<String>::new());
    let gh = |args: &[&str], input: Option<&str>| {
        calls
            .borrow_mut()
            .push(args.iter().map(|a| (*a).to_owned()).collect());
        if let Some(i) = input {
            bodies.borrow_mut().push(i.to_owned());
        }
        Ok(String::new())
    };
    assert_eq!(conform::sweep(&issues, &plan_of, &gh), [10]);
    let body = bodies.borrow()[0].clone();
    assert!(
        body.contains("All 3 Tasks of #10")
            && body.contains("> Row `late_game` at 1.5 ticks/s.")
            && !body.contains("hint"),
        "{body}"
    );
    // The label comes first, so a failed label never means a second comment.
    assert_eq!(
        calls.borrow()[1][..],
        ["issue", "edit", "10", "--add-label", "success-check"]
    );
    assert_eq!(calls.borrow()[2][..3], ["issue", "comment", "10"]);
    // A failing comment takes the label back and reports nothing.
    let seen = RefCell::new(Vec::<String>::new());
    let fail = |a: &[&str], _: Option<&str>| {
        seen.borrow_mut().push(a.join(" "));
        if a[1] == "comment" {
            Err("boom".to_owned())
        } else {
            Ok(String::new())
        }
    };
    assert!(conform::sweep(&issues, &plan_of, &fail).is_empty());
    assert_eq!(
        seen.borrow().last().unwrap(),
        "issue edit 10 --remove-label success-check"
    );
    // Fewer sub-issues than the plan lists Tasks: not done yet.
    let long = "## Tasks\n- [ ] a (S)\n- [ ] b (S)\n- [ ] c (S)\n- [ ] d (S)\n\n## Success measure\nRow.\n";
    let early = |_: u64| Some(long.to_owned());
    assert!(conform::sweep(&issues, &early, &gh).is_empty());
}

#[test]
fn the_plan_joins_the_reviewers_task() {
    let c = conform::Conformance {
        story: 10,
        text: "# Plan\n".into(),
    };
    let s = c.section();
    assert!(
        s.contains("## The plan this change implements")
            && s.contains("Story #10 (its issue body)"),
        "{s}"
    );
}

#[test]
fn the_plan_reviewer_joins_a_code_review_and_never_a_closing_one() {
    let c = conform::Conformance {
        story: 10,
        text: "# Plan\n".into(),
    };
    let (mut personas, mut task) = (vec!["correctness".to_owned()], "description".to_owned());
    conform::apply(std::slice::from_ref(&c), &mut personas, &mut task);
    assert_eq!(personas, ["correctness", "plan-conformance"]);
    assert!(task.starts_with("description\n\n## The plan this change implements"));
    let mut reviewers = Vec::new();
    let mut combined = String::new();
    let second = conform::Conformance {
        story: 20,
        text: "Second".into(),
    };
    conform::apply(&[c, second], &mut reviewers, &mut combined);
    assert_eq!(reviewers, ["plan-conformance"]);
    assert!(
        combined.contains("Story #10")
            && combined.contains("Story #20")
            && combined.contains("Second")
    );
    let (mut personas, mut task) = (vec!["correctness".to_owned()], "d".to_owned());
    conform::apply(&[], &mut personas, &mut task);
    assert_eq!((personas.len(), task.as_str()), (1, "d"));
}

#[test]
fn plan_passed_counts_only_for_the_plan_the_verdict_reviewed() {
    let plan = "the plan";
    let verdict = |text: &str, pass: bool| {
        format!(
            "**Plan review**\n{}\n",
            hold::marker(&body::hash(text), pass)
        )
    };
    let run = |body_text: &str, comments: &[String]| {
        let mut issues = vec![
            issue(10, "Story", &["plan-passed"], "M", None),
            issue(11, "Story", &[], "M", None),
        ];
        let answer = json!({"data": {"repository": {"issue": {
            "body": body_text,
            "comments": {"nodes": comments.iter().map(|c| json!({"body": c})).collect::<Vec<_>>()}
        }}}});
        let seen = std::cell::Cell::new(0);
        let graphql = |_: &str, v: &Value| {
            seen.set(seen.get() + 1);
            assert_eq!(v["number"], 10);
            Ok(answer.clone())
        };
        hold::verify(&mut issues, &graphql, ("o", "r")).unwrap();
        assert_eq!(seen.get(), 1, "only the labelled Story is read");
        issues[0].labels.clone()
    };
    let stored = body::embed("x", plan);
    let pass = [verdict(plan, true)];
    assert_eq!(run(&stored, &pass), ["plan-passed"]);
    // Edited after the pass: the label no longer counts.
    assert!(run(&body::embed("x", "edited"), &pass).is_empty());
    // The latest verdict rules: a later failure, or no verdict at all.
    let failed = [verdict(plan, true), verdict(plan, false)];
    assert!(run(&stored, &failed).is_empty());
    let repassed = [
        verdict(plan, false),
        verdict("old", true),
        verdict(plan, true),
    ];
    assert_eq!(run(&stored, &repassed), ["plan-passed"]);
    assert!(run(&stored, &["chat".to_owned()]).is_empty());
    assert!(run("no plan block", &pass).is_empty());
}
