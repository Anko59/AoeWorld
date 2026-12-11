use crate::planning::{
    duel,
    plan::{body, check, story::Story},
    tree::Issue,
};

fn issue(
    number: u64,
    kind: &str,
    title: &str,
    parent: Option<u64>,
    labels: &[&str],
    size: &str,
) -> Issue {
    let mut i = Issue {
        number,
        kind: kind.into(),
        title: title.into(),
        parent,
        labels: labels.iter().map(|l| (*l).to_owned()).collect(),
        ..Default::default()
    };
    if !size.is_empty() {
        i.fields.insert("Size".into(), size.into());
    }
    i
}

fn read(issue: Issue, body: &str) -> Story {
    Story {
        issue,
        body: body.into(),
        open: true,
        goal: None,
    }
}

const PLAN: &str = "## Success measure\nFarms stay full for ten minutes.\n\n## Tasks\n- [ ] Refill (S) · Test: refill_keeps_food asserts food stays\n";

#[test]
fn the_task_text_has_the_title_the_body_and_the_reviewed_plan() {
    let story = read(
        issue(
            10,
            "Story",
            "Farms refill on their own",
            Some(1),
            &["plan-passed"],
            "M",
        ),
        &body::embed("The owner's words.", PLAN),
    );
    let task = read(
        issue(11, "Task", "Refill a farm", Some(10), &[], "S"),
        "Do the refill.",
    );
    let text = duel::compose(&task, Some(&story)).unwrap();
    assert!(
        text.starts_with("Refill a farm\n\nDo the refill.\n"),
        "{text}"
    );
    assert!(text.contains("## Story #10: Farms refill on their own"));
    assert!(text.contains("### Success measure\n\nFarms stay full for ten minutes."));
    assert!(text.contains("### Reviewed plan\n\n## Success measure"));
    assert!(text.contains("Test: refill_keeps_food"));
    let long = read(issue(12, "Task", &"word ".repeat(30), None, &[], ""), "b");
    let first = duel::compose(&long, None)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .to_owned();
    assert!(
        first.chars().count() <= 72 && first.ends_with('…'),
        "{first}"
    );
    // A big Story whose body lost its plan cannot feed a duel.
    let bare = read(
        issue(10, "Story", "S", Some(1), &["plan-passed"], "L"),
        "words",
    );
    assert!(
        duel::compose(&task, Some(&bare))
            .unwrap_err()
            .contains("holds no plan")
    );
    // A small Story has no plan: its body stands in.
    let small = read(
        issue(10, "Story", "Small", Some(1), &[], "S"),
        "Small words.",
    );
    assert!(
        duel::compose(&task, Some(&small))
            .unwrap()
            .contains("Small words.")
    );
}

#[test]
fn a_duel_waits_for_the_plan_and_never_runs_on_a_goal_or_a_story_with_tasks() {
    let tree = |labels: &[&str], size: &str| {
        vec![
            issue(10, "Story", "S", Some(1), labels, size),
            issue(11, "Task", "T", Some(10), &[], "S"),
        ]
    };
    let ok = tree(&["plan-passed"], "M");
    assert_eq!(duel::refusal(&ok[1], &ok), None);
    let unplanned = tree(&[], "M");
    assert!(
        duel::refusal(&unplanned[1], &unplanned)
            .unwrap()
            .contains("plan has not passed")
    );
    let vetoed = tree(&["plan-passed", "plan-vetoed"], "M");
    assert!(
        duel::refusal(&vetoed[1], &vetoed)
            .unwrap()
            .contains("vetoed")
    );
    let small = tree(&[], "S");
    assert_eq!(duel::refusal(&small[1], &small), None);
    let goal = issue(1, "Goal", "G", None, &[], "");
    assert!(duel::refusal(&goal, &[]).unwrap().contains("Goal"));
    let mut with_tasks = issue(10, "Story", "S", Some(1), &[], "S");
    with_tasks.children = (2, 0);
    assert!(
        duel::refusal(&with_tasks, &[])
            .unwrap()
            .contains("Story with Tasks")
    );
    let lone = issue(20, "Story", "Lone", Some(1), &[], "S");
    assert_eq!(duel::refusal(&lone, &[]), None);
    let big = issue(21, "Story", "Big", Some(1), &[], "L");
    assert!(
        duel::refusal(&big, &[])
            .unwrap()
            .contains("make plan STORY=21")
    );
}

#[test]
fn game_code_ships_for_a_bug_or_what_make_duel_accepts_with_its_commits() {
    let phases = |p: &[&str]| p.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let both = phases(&["tests", "implementation"]);
    assert_eq!(duel::judge(11, &both).unwrap(), Vec::<String>::new());
    let trimmed = phases(&["tests", "implementation", "test-trim"]);
    assert!(duel::judge(11, &trimmed).unwrap()[0].contains("trimmed"));
    let error = duel::judge(11, &phases(&["tests"])).unwrap_err();
    assert!(error.contains("Harness-Phase: implementation"), "{error}");
    assert!(
        error.contains("make duel DUEL_ISSUE=11 DUEL_RUNTIME="),
        "{error}"
    );
    assert!(!error.contains("SHIP_NO_DUEL"), "no waiver: {error}");
    let both_missing = duel::judge(11, &[]).unwrap_err();
    assert!(both_missing.contains("Harness-Phase: tests` and `Harness-Phase: implementation"));
    let bug = issue(5, "Bug", "B", Some(1), &[], "");
    let small_story = issue(20, "Story", "Lone", Some(1), &[], "S");
    let small_task = issue(21, "Task", "T", Some(20), &[], "");
    let loose_task = issue(22, "Task", "Finding", Some(1), &[], "");
    let big = issue(23, "Story", "Big", Some(1), &[], "L");
    let tree = [
        bug.clone(),
        small_story.clone(),
        small_task.clone(),
        loose_task.clone(),
        big.clone(),
    ];
    assert_eq!(
        duel::placement(Some(&bug), &tree, 5),
        Ok(false),
        "a Bug skips the duel"
    );
    for dueled in [&small_story, &small_task, &loose_task] {
        assert_eq!(
            duel::placement(Some(dueled), &tree, dueled.number),
            Ok(true)
        );
    }
    let unplanned = duel::placement(Some(&big), &tree, 23).unwrap_err();
    assert!(unplanned.contains("make plan STORY=23"), "{unplanned}");
    let missing = duel::placement(None, &tree, 99).unwrap_err();
    assert!(missing.contains("#99 is not an open issue"), "{missing}");
}

#[test]
fn every_task_of_a_plan_names_its_failing_test() {
    let plan = |tasks: &str| {
        format!(
            "## The owner's words\n> w\n\n## What the owner will notice\nA.\n\n## Success measure\nB.\n\n## Design\nC.\n\n## Alternatives rejected\nD.\n\n## Risks\nE.\n\n## Tasks\n{tasks}\n\n## Out of scope\nF.\n"
        )
    };
    assert!(
        check::check(&plan(
            "- [ ] one (S) · Test: a_test fails now\n- [ ] two (M)\n  Test: another_test asserts x"
        ))
        .is_empty()
    );
    let problems = check::check(&plan(
        "- [ ] one (S) · Test: a_test\n- [ ] Refill the farm (S)\n- [ ] three (S) · Test:",
    ));
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].contains("Refill the farm") && problems[0].contains("Test:"),
        "{problems:?}"
    );
}

#[test]
fn commit_trailers_are_read_by_key() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let run = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    };
    run(&["init", "-q", "-b", "task"]);
    run(&["commit", "-q", "--allow-empty", "-m", "base"]);
    run(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "t\n\nHarness-Phase: test-trim\nDuel-Fold: a::x -> a::y\nCo-Authored-By: x <x@y>",
    ]);
    assert_eq!(
        duel::trailers(root, "HEAD~1", "HEAD", "Harness-Phase").unwrap(),
        vec!["test-trim".to_owned()]
    );
    assert_eq!(
        duel::trailers(root, "HEAD~1", "HEAD", "Duel-Fold").unwrap(),
        vec!["a::x -> a::y".to_owned()]
    );
}

#[test]
fn code_written_before_its_issue_is_refused() {
    let filed = "2026-12-10T11:53:00Z";
    let filed_at = crate::perf_comment::epoch_seconds(filed).unwrap();
    let after = format!("{}\n{}\n", filed_at + 60, filed_at + 600);
    assert!(duel::older_than_issue(1779, filed, &after).is_ok());
    let prototype = format!("{}\n{}\n", filed_at + 60, filed_at - 3_600);
    let refused = duel::older_than_issue(1779, filed, &prototype).unwrap_err();
    assert!(
        refused.contains("60 minutes before #1779") && refused.contains("Experiment"),
        "{refused}"
    );
    assert!(
        duel::older_than_issue(1779, "", &prototype).is_ok(),
        "an unknown filing time"
    );
}

#[test]
fn a_stacked_branch_is_judged_by_its_own_commits_not_its_parents() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let git = |args: &[&str], date: &str| {
        let ok = std::process::Command::new("git")
            .current_dir(root)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q", "-b", "dev"], "1000000000 +0000");
    git(
        &["commit", "-q", "--allow-empty", "-m", "base"],
        "1000000000 +0000",
    );
    git(&["checkout", "-q", "-b", "child"], "1000000000 +0000");
    git(
        &["commit", "-q", "--allow-empty", "-m", "parent's"],
        "1700000000 +0000",
    );
    git(
        &["update-ref", "refs/remotes/origin/task/1-parent", "HEAD"],
        "1700000000 +0000",
    );
    git(
        &["commit", "-q", "--allow-empty", "-m", "own"],
        "1800000000 +0000",
    );
    git(
        &["update-ref", "refs/remotes/origin/child", "HEAD"],
        "1800000000 +0000",
    );
    let times = duel::own_author_times(root, "dev").unwrap();
    assert_eq!(
        times.trim(),
        "1800000000",
        "the parent's commit is the parent's"
    );
    // A pushed prototype is not a Task branch: code built on it still counts.
    git(
        &["update-ref", "-d", "refs/remotes/origin/task/1-parent"],
        "1700000000 +0000",
    );
    git(
        &["update-ref", "refs/remotes/origin/prototype", "HEAD~1"],
        "1700000000 +0000",
    );
    let times = duel::own_author_times(root, "dev").unwrap();
    assert_eq!(times.lines().count(), 2, "{times}");
    // A pushed child holds every commit of its parent: then all of them count.
    git(
        &[
            "update-ref",
            "refs/remotes/origin/task/3-grandchild",
            "HEAD",
        ],
        "1800000000 +0000",
    );
    let times = duel::own_author_times(root, "dev").unwrap();
    assert_eq!(times.lines().count(), 2, "{times}");
}

#[test]
fn only_a_story_or_task_with_the_owners_label_is_in_the_free_lane() {
    let labelled = |kind: &str, labels: &[&str]| {
        let mut item = issue(30, kind, "Free", Some(1), &[], "L");
        item.labels = labels.iter().map(|l| (*l).to_owned()).collect();
        item
    };
    assert!(duel::free_lane(&labelled("Story", &[duel::FREE_LANE])));
    assert!(duel::free_lane(&labelled("Task", &["x", duel::FREE_LANE])));
    // A big unplanned Story that the duel refuses is still free with the label.
    let big = labelled("Story", &[duel::FREE_LANE]);
    assert!(duel::placement(Some(&big), std::slice::from_ref(&big), 30).is_err());
    assert!(duel::free_lane(&big));
    for (kind, labels) in [
        ("Story", &[][..]),
        ("Task", &["free"][..]),
        ("Goal", &[duel::FREE_LANE][..]),
        ("Experiment", &[duel::FREE_LANE][..]),
        ("Bug", &[duel::FREE_LANE][..]),
    ] {
        assert!(
            !duel::free_lane(&labelled(kind, labels)),
            "{kind} {labels:?}"
        );
    }
}
