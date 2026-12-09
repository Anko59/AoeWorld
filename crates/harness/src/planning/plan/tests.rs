use super::{check, conform, create, hold, review, story, template};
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
fn filled() -> String {
    let template = include_str!("../../../../../docs/plans/TEMPLATE.md");
    create(&story_issue("Story"), template, "2026-12-09")
        .unwrap()
        .1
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
    let plan = "# Plan: x\n\n## The owner's words\n> w\n\n## What the owner will notice\nA.\n\n## Success measure\nB.\n\n## Design\nC.\n\n## Alternatives rejected\nD.\n\n## Risks\nE.\n\n## Tasks\n- [ ] one (S)\n\n## Out of scope\nF.\n";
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

#[test]
fn the_story_comes_from_the_file_name() {
    assert_eq!(check::story_of("docs/plans/1601-armies.md"), Some(1601));
    assert_eq!(check::story_of("docs/plans/README.md"), None);
    assert_eq!(template::slug("!!!"), "plan");
    assert_eq!(
        check::section("## A\nx\n<!-- no -->\n## B\ny\n", "A").as_deref(),
        Some("x")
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
    assert!(held(&tree(&[], "S")).is_none());
    assert!(held(&tree(&[], "")).is_none());
    assert!(
        held(&tree(&["plan-passed", "plan-vetoed"], "S"))
            .unwrap()
            .contains("vetoed")
    );
    // A Task under a Goal, or an orphan, is not held.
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
    review::publish(
        &gh,
        7,
        "docs/plans/7-x.md",
        "plan",
        &verdict([9, 9, 8], &[]),
        false,
    )
    .unwrap();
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
    review::publish(
        &gh,
        7,
        "docs/plans/7-x.md",
        "plan",
        &verdict([9, 7, 9], &[]),
        true,
    )
    .unwrap();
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
    let ok = "# Plan: x\n\n## The owner's words\n> w\n\n## What the owner will notice\nA.\n\n## Success measure\nB.\n\n## Design\nC.\n\n## Alternatives rejected\nD.\n\n## Risks\nE.\n\n## Tasks\n- [ ] one (S)\n\n## Out of scope\nF.\n";
    assert_eq!(
        review::prepare("docs/plans/7-x.md", ok, &story(7, "Story", &[])).unwrap(),
        7
    );
    assert!(
        review::prepare("docs/plans/8-x.md", ok, &story(7, "Story", &[]))
            .unwrap_err()
            .contains("not #7")
    );
    assert!(
        review::prepare("docs/plans/7-x.md", ok, &story(7, "Task", &[]))
            .unwrap_err()
            .contains("not a Story")
    );
    assert!(
        review::prepare(
            "docs/plans/7-x.md",
            ok,
            &story(7, "Story", &["plan-vetoed"])
        )
        .unwrap_err()
        .contains("vetoed")
    );
    assert!(
        review::prepare("docs/plans/7-x.md", "# x", &story(7, "Story", &[]))
            .unwrap_err()
            .contains("not ready")
    );
    assert!(review::prepare("README.md", ok, &story(7, "Story", &[])).is_err());
    for bad in [
        "/tmp/7-x.md",
        "docs/plans/../7-x.md",
        "docs/plans/a/7-x.md",
        "docs/7-x.md",
    ] {
        assert!(
            review::prepare(bad, ok, &story(7, "Story", &[]))
                .unwrap_err()
                .contains("directly in docs/plans"),
            "{bad}"
        );
    }
    // A failing re-review of a Story with no label has nothing to remove.
    let calls = RefCell::new(0);
    let gh = |_: &[&str], _: Option<&str>| {
        *calls.borrow_mut() += 1;
        Ok(String::new())
    };
    review::publish(
        &gh,
        7,
        "docs/plans/7-x.md",
        "p",
        &verdict([9, 7, 9], &[]),
        false,
    )
    .unwrap();
    assert_eq!(*calls.borrow(), 1);
    // A failed removal is an error: the Tasks must not stay ready unnoticed.
    let fail = |a: &[&str], _: Option<&str>| {
        if a.contains(&"--remove-label") {
            Err("boom".to_owned())
        } else {
            Ok(String::new())
        }
    };
    assert!(
        review::publish(
            &fail,
            7,
            "docs/plans/7-x.md",
            "p",
            &verdict([9, 7, 9], &[]),
            true
        )
        .is_err()
    );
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
    let plan_of = |n: u64| (n == 10).then(|| ("docs/plans/10-x.md".to_owned(), plan.to_owned()));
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
    let early = |_: u64| Some(("docs/plans/10-x.md".to_owned(), long.to_owned()));
    assert!(conform::sweep(&issues, &early, &gh).is_empty());
}

#[test]
fn the_plan_joins_the_reviewers_task() {
    let c = conform::Conformance {
        story: 10,
        path: "docs/plans/10-x.md".into(),
        text: "# Plan\n".into(),
    };
    let s = c.section();
    assert!(
        s.contains("## The plan this change implements")
            && s.contains("Story #10, `docs/plans/10-x.md`"),
        "{s}"
    );
}

#[test]
fn the_plan_reviewer_joins_a_code_review_and_never_a_closing_one() {
    let c = conform::Conformance {
        story: 10,
        path: "docs/plans/10-x.md".into(),
        text: "# Plan\n".into(),
    };
    let (mut personas, mut task) = (vec!["correctness".to_owned()], "description".to_owned());
    conform::apply(Some(&c), &mut personas, &mut task);
    assert_eq!(personas, ["correctness", "plan-conformance"]);
    assert!(task.starts_with("description\n\n## The plan this change implements"));
    let (mut personas, mut task) = (vec!["correctness".to_owned()], "d".to_owned());
    conform::apply(None, &mut personas, &mut task);
    assert_eq!((personas.len(), task.as_str()), (1, "d"));
}
