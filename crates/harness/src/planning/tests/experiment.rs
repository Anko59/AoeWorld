use crate::planning::{
    experiment::{self, guard, report},
    health, link, next,
    plan::{check, hold, story::Story},
    roadmap, take,
    tree::Issue,
};
use crate::review::plans::{EXPERIMENT_LENSES, Lens, Verdict};
use serde_json::{Value, json};
use std::cell::RefCell;

/// 2026-12-09T00:00:00Z
const NOW: i64 = 1_796_774_400;

fn issue(number: u64, kind: &str, parent: Option<u64>, status: &str) -> Issue {
    Issue {
        number,
        id: format!("I_{number}"),
        title: format!("Does culling help {number}"),
        url: format!("https://github.com/o/r/issues/{number}"),
        kind: kind.into(),
        parent,
        status: status.into(),
        created: "2026-12-01T00:00:00Z".into(),
        ..Default::default()
    }
}

#[test]
fn the_body_gives_the_timebox_and_the_source_experiment() {
    assert_eq!(experiment::hours_in("6 hours"), Some(6));
    assert_eq!(experiment::hours_in("about 2 days"), Some(48));
    assert_eq!(experiment::hours_in("soon"), None);
    assert_eq!(experiment::hours_in("0 hours"), None);
    let body = "## Question\n\nq\n\n## Timebox\n\n<!-- hours -->\n8h\n\n## Stop rule\n\nx";
    assert_eq!(experiment::timebox_hours(body), Some(8));
    assert_eq!(experiment::timebox_hours("no sections"), None);
    assert_eq!(
        experiment::source_of("Source: experiment #1700\n\ntext"),
        Some(1700)
    );
    assert_eq!(experiment::source_of("source experiment 3"), None);
    assert!(experiment::ci_howto("exp/5-x").contains("gh workflow run ci.yml --ref exp/5-x"));
}

#[test]
fn an_experiment_lives_under_a_goal_or_a_story_and_make_story_files_one() {
    assert!(link::allowed_under(Some("Experiment"), "Goal").is_ok());
    assert!(link::allowed_under(Some("Experiment"), "Story").is_ok());
    assert!(link::allowed_under(Some("Experiment"), "Task").is_err());
    let (_, placement) = link::split("T\ntype: Experiment\nparent: #5\n\nBody").unwrap();
    assert_eq!(placement.kind.as_deref(), Some("Experiment"));
    let doc = crate::planning::story::document(
        "Does culling help\ntype: Experiment\nparent: #5\narea: scale\nsource: agent\n\nBody",
    )
    .unwrap();
    assert!(
        doc.contains("type: Experiment") && !doc.contains("type: Story"),
        "{doc}"
    );
    assert!(doc.contains("status: Backlog"));
    let bug = "T\ntype: Bug\nparent: #5\narea: scale\nsource: agent\n\nB";
    assert!(crate::planning::story::document(bug).is_err());
}

#[test]
fn make_take_and_make_experiment_each_refuse_the_other_kind() {
    let exp = issue(7, "Experiment", Some(1), "Backlog");
    let task = issue(8, "Task", Some(1), "Backlog");
    assert!(
        take::kind_refusal(&exp, false)
            .unwrap()
            .contains("make experiment ISSUE=7")
    );
    assert!(
        take::kind_refusal(&task, true)
            .unwrap()
            .contains("make take ISSUE=8")
    );
    assert!(take::kind_refusal(&exp, true).is_none() && take::kind_refusal(&task, false).is_none());
    let graphql = |_: &str, _: &Value| -> take::Result<Value> {
        Ok(json!({"data": {
            "viewer": {"id": "U", "login": "me"},
            "repository": {"planningStatuses": {"nodes": [{"id": "S", "name": "In progress"}]}, "issue": {"id": "I_7"}}
        }}))
    };
    let branch = take::take_as(&graphql, std::slice::from_ref(&exp), ("o", "r"), 7, true).unwrap();
    assert_eq!(branch, "exp/7-does-culling-help-7");
    let never = |_: &str, _: &Value| -> take::Result<Value> { Err("no call".into()) };
    let error = take::take(&never, std::slice::from_ref(&exp), ("o", "r"), 7).unwrap_err();
    assert!(
        error.contains("make take: ") && error.contains("nothing was changed"),
        "{error}"
    );
}

#[test]
fn next_ranks_experiments_like_tasks_and_names_their_command() {
    let mut exp = issue(7, "Experiment", Some(1), "Todo");
    exp.fields.insert("Priority".into(), "P0".into());
    let task = issue(8, "Task", Some(1), "Todo");
    let issues = [task, exp];
    let ranked: Vec<u64> = next::rank(&issues).iter().map(|i| i.number).collect();
    assert_eq!(ranked, [7, 8]);
    assert_eq!(next::hint(&issues[1]), "make experiment ISSUE=7");
    assert!(next::hint(&issues[0]).starts_with("make duel DUEL_ISSUE=8"));
    assert!(
        crate::planning::duel::refusal(&issues[1], &issues)
            .unwrap()
            .contains("no duel")
    );
}

#[test]
fn the_roadmap_marks_experiments_under_a_goal_or_its_stories() {
    let goal = issue(1, "Goal", None, "");
    let story = issue(2, "Story", Some(1), "Todo");
    let direct = issue(3, "Experiment", Some(1), "In progress");
    let nested = issue(4, "Experiment", Some(2), "Backlog");
    let other = issue(5, "Experiment", None, "Backlog");
    let said = roadmap::report(&[goal, story, direct, nested, other]);
    assert!(said.contains("[experiment] Does culling help 3"), "{said}");
    assert!(said.contains("[experiment] Does culling help 4"), "{said}");
    assert!(!said.contains("#5 "), "{said}");
}

#[test]
fn the_gardener_lists_overdue_experiments_and_idle_adoptions() {
    let mut late = issue(7, "Experiment", Some(1), "In progress");
    (late.timebox_hours, late.taken_at) = (Some(6), "2026-12-08T10:00:00Z".into());
    let mut fine = issue(8, "Experiment", Some(1), "In progress");
    (fine.timebox_hours, fine.taken_at) = (Some(48), "2026-12-08T10:00:00Z".into());
    let mut unboxed = issue(9, "Experiment", Some(1), "In progress");
    unboxed.taken_at = "2026-11-01T10:00:00Z".into();
    let mut idle = issue(10, "Task", Some(1), "Todo");
    (idle.from_experiment, idle.created) = (Some(7), "2026-11-20T00:00:00Z".into());
    let mut recent = issue(11, "Task", Some(1), "Todo");
    (recent.from_experiment, recent.created) = (Some(7), "2026-12-08T00:00:00Z".into());
    let mut started = issue(12, "Task", Some(1), "In progress");
    (started.from_experiment, started.created) = (Some(7), "2026-11-20T00:00:00Z".into());
    let body = health::render(&[late, fine, unboxed, idle, recent, started], NOW);
    let section = |title: &str| {
        let start = body
            .find(&format!("## {title}"))
            .unwrap_or_else(|| panic!("{body}"));
        body[start..].split("\n## ").next().unwrap().to_owned()
    };
    let overdue = section("Experiments In progress past their Timebox");
    assert!(
        overdue.contains("#7") && overdue.contains("Timebox 6 h"),
        "{overdue}"
    );
    assert!(
        !overdue.contains("#8") && !overdue.contains("#9"),
        "{overdue}"
    );
    let adopted = section("Adopted experiments");
    assert!(
        adopted.contains("#10") && adopted.contains("experiment #7"),
        "{adopted}"
    );
    assert!(
        !adopted.contains("#11") && !adopted.contains("#12"),
        "{adopted}"
    );
}

fn good_report(head: &str, decision: &str) -> String {
    format!(
        "## Question\n\nDoes culling help?\n\n## Result\n\nticks 8.1 -> 9.4 (+16%)\n\n## Commit\n\n{}\n\n## Evidence\n\nevidence/exp-7/counters.json\n\n## Decision\n\n{decision}: it clears the +10% bar.\n",
        &head[..10]
    )
}

#[test]
fn a_report_needs_its_five_sections_numbers_the_head_commit_and_its_decision_first() {
    let head = "0123456789abcdef0123456789abcdef01234567";
    let ok = good_report(head, "adopt");
    assert!(report::problems(&ok, report::Decision::Adopt, head).is_empty());
    let wrong = report::problems(&ok, report::Decision::Reject, head);
    assert!(
        wrong
            .iter()
            .any(|p| p.contains("must begin with the decision, `reject`")),
        "{wrong:?}"
    );
    let other = "ffffffffff".to_owned() + &head[10..];
    assert!(
        report::problems(&ok, report::Decision::Adopt, &other)
            .iter()
            .any(|p| p.contains("Commit"))
    );
    let bad = "## Question\n\nq\n\n## Result\n\nit was faster\n\n## Decision\n\nadopt\n";
    let problems = report::problems(bad, report::Decision::Adopt, head).join("\n");
    for needle in [
        "`## Commit` is missing",
        "`## Evidence` is missing",
        "holds no number",
    ] {
        assert!(problems.contains(needle), "{needle}\n{problems}");
    }
    assert!(report::Decision::parse("maybe").is_err());
}

fn experiment_story() -> Story {
    let mut issue = issue(7, "Experiment", Some(2), "In progress");
    issue.fields.insert("Area".into(), "scale".into());
    Story {
        issue,
        body: String::new(),
        open: true,
        goal: Some((2, "Scale".into())),
    }
}

type Calls = RefCell<Vec<(Vec<String>, Option<String>)>>;

fn run(
    decision: report::Decision,
    seen: &str,
    adopt_as: &str,
) -> (Vec<String>, Calls, RefCell<Vec<String>>) {
    let head = "0123456789abcdef0123456789abcdef01234567";
    let text = good_report(head, decision.word());
    let story = experiment_story();
    let input = report::Input {
        experiment: &story,
        report: &text,
        decision,
        adopt_as,
        head,
        tag_url: "https://github.com/o/r/tree/exp/7",
    };
    let calls: Calls = RefCell::new(Vec::new());
    let filed = RefCell::new(Vec::new());
    let gh = |args: &[&str], stdin: Option<&str>| {
        calls.borrow_mut().push((
            args.iter().map(|a| (*a).to_owned()).collect(),
            stdin.map(str::to_owned),
        ));
        Ok(if args.contains(&"view") {
            seen.to_owned()
        } else {
            String::new()
        })
    };
    let file = |doc: &str| -> Result<Option<u64>, String> {
        filed.borrow_mut().push(doc.to_owned());
        Ok(Some(99))
    };
    let said = report::publish(&gh, &file, &input).unwrap();
    (said, calls, filed)
}

#[test]
fn adopting_files_a_task_under_the_same_parent_comments_the_decision_first_and_closes() {
    let (said, calls, filed) = run(report::Decision::Adopt, "{\"comments\":[]}", "Task");
    let doc = filed.borrow()[0].clone();
    for needle in [
        "Adopt: Does culling help 7\ntype: Task\nparent: #2\narea: scale\nsource: agent\nstatus: Todo\n",
        "\nSource: experiment #7\n",
        "SHIP_NO_DUEL=experiment #7",
        "ticks 8.1 -> 9.4",
    ] {
        assert!(doc.contains(needle), "{needle}\n{doc}");
    }
    let calls = calls.borrow();
    let comment = calls
        .iter()
        .find(|c| c.0[..2] == ["issue", "comment"])
        .unwrap();
    let body = comment.1.clone().unwrap();
    assert!(
        body.starts_with("**Decision: adopt** (adopted as Task #99)"),
        "{body}"
    );
    assert!(body.contains(report::MARKER) && body.contains("Tag: `exp/7`"));
    assert_eq!(
        calls.last().unwrap().0,
        ["issue", "close", "7", "--reason", "completed"]
    );
    assert!(said.iter().any(|s| s == "filed #99"));
    let (_, _, story) = run(report::Decision::Adopt, "{}", "Story");
    assert!(story.borrow()[0].contains("type: Story"));
}

#[test]
fn rejecting_files_nothing_and_inconclusive_files_a_linked_follow_up_experiment() {
    let (_, calls, filed) = run(report::Decision::Reject, "{}", "Task");
    assert!(filed.borrow().is_empty());
    assert_eq!(calls.borrow().last().unwrap().0[4..], ["completed"]);
    let (_, calls, filed) = run(report::Decision::Inconclusive, "{}", "Task");
    let doc = filed.borrow()[0].clone();
    assert!(
        doc.starts_with(
            "Follow-up of experiment #7: Does culling help 7\ntype: Experiment\nparent: #2\n"
        ),
        "{doc}"
    );
    assert!(doc.contains("Source: experiment #7") && doc.contains("status: Backlog"));
    let calls = calls.borrow();
    let body = calls
        .iter()
        .find(|c| c.0[1] == "comment")
        .unwrap()
        .1
        .clone()
        .unwrap();
    assert!(
        body.starts_with("**Decision: inconclusive** (follow-up Experiment #99)"),
        "{body}"
    );
    assert_eq!(calls.last().unwrap().0[4..], ["not planned"]);
}

#[test]
fn a_second_report_does_not_comment_again() {
    let seen = format!("{{\"comments\":[{{\"body\":\"x {}\"}}]}}", report::MARKER);
    let (said, calls, _) = run(report::Decision::Reject, &seen, "Task");
    assert!(said[0].contains("already has its report comment"));
    assert!(calls.borrow().iter().all(|c| c.0[1] != "comment"));
}

#[test]
fn recordings_saves_and_large_binaries_stay_out_and_ship_refuses_an_experiment_branch() {
    let entries = [
        ("src/a.rs".to_owned(), false, 90_000),
        ("evidence/run.mp4".to_owned(), true, 10),
        ("saves/asia.save".to_owned(), true, 5),
        ("data/big.json".to_owned(), false, 2 << 20),
        ("img/shot.png".to_owned(), true, 200 << 10),
        ("img/icon.png".to_owned(), true, 2 << 10),
    ];
    let said = guard::refused(&entries).join("\n");
    for hit in ["run.mp4", "asia.save", "big.json", "shot.png"] {
        assert!(said.contains(hit), "{hit}\n{said}");
    }
    assert!(
        !said.contains("a.rs") && !said.contains("icon.png"),
        "{said}"
    );
    assert!(
        guard::refuse_ship("exp/7-culling")
            .unwrap_err()
            .contains("make report")
    );
    assert!(guard::refuse_ship("task/7-x").is_ok());
}

#[test]
fn an_adopted_task_must_bring_a_test_file() {
    assert_eq!(guard::named("experiment #7"), Some(7));
    assert_eq!(guard::named("experiment #7 adopted"), Some(7));
    assert_eq!(guard::named("a one-line fix"), None);
    for path in [
        "crates/a/tests/x.rs",
        "crates/a/src/tests.rs",
        "web/a.test.ts",
        "b/foo_test.rs",
    ] {
        assert!(guard::is_test(path), "{path}");
    }
    let none = ["crates/a/src/lib.rs".to_owned()];
    assert!(
        guard::require_test(7, &none)
            .unwrap_err()
            .contains("at least one test file")
    );
    let some = [
        "crates/a/src/lib.rs".to_owned(),
        "crates/a/src/tests.rs".to_owned(),
    ];
    assert_eq!(
        guard::require_test(7, &some).unwrap(),
        ["crates/a/src/tests.rs"]
    );
}

#[test]
fn the_branch_diff_lists_added_files_with_their_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    git(&["init", "-q"]);
    std::fs::write(dir.path().join("a.txt"), "a").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    let base = git(&["rev-parse", "HEAD"]);
    std::fs::write(dir.path().join("b.rs"), "fn b() {}\n").unwrap();
    std::fs::write(dir.path().join("c.bin"), [0u8, 1, 2, 0, 0]).unwrap();
    std::fs::remove_file(dir.path().join("a.txt")).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "work"]);
    let mut found = guard::entries(dir.path(), &base).unwrap();
    found.sort();
    assert_eq!(
        found,
        [
            ("b.rs".to_owned(), false, 10),
            ("c.bin".to_owned(), true, 5)
        ]
    );
}

#[test]
fn an_experiment_plan_has_its_sections_one_lens_and_its_own_hold() {
    let plan = "Experiment: x\n\n## Question\n\nq\n\n## Hypothesis and expected size\n\n+10%\n\n## Method\n\nm\n\n## Timebox\n\n6 hours\n\n## Stop rule\n\ns\n\n## Decisions possible\n\nd\n";
    assert!(check::check_experiment(plan).is_empty());
    let vague = plan.replace("6 hours", "soon");
    assert!(check::check_experiment(&vague)[0].contains("Timebox"));
    assert!(check::check_experiment("## Question\n\nq\n").len() >= 5);
    let verdict = |grade: u8| Verdict {
        lenses: vec![Lens {
            name: EXPERIMENT_LENSES[0],
            written: grade,
            grade,
            summary: "s".into(),
        }],
        experiment: true,
        ..Default::default()
    };
    assert!(verdict(8).passes() && !verdict(7).passes());
    assert!(verdict(9).markdown("x").contains("performance-method"));
    let mut big = issue(7, "Experiment", Some(1), "Backlog");
    big.fields.insert("Size".into(), "M".into());
    assert!(
        hold::hold(&big, &[big.clone()])
            .unwrap()
            .contains("big Experiment")
    );
    big.labels = vec!["plan-passed".into()];
    assert!(hold::hold(&big, &[big.clone()]).is_none());
    big.labels = vec!["plan-vetoed".into()];
    assert!(hold::hold(&big, &[big.clone()]).unwrap().contains("vetoed"));
    assert!(hold::hold(&issue(8, "Experiment", None, ""), &[]).is_none());
}
