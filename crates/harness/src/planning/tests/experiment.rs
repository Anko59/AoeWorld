use crate::planning::{
    experiment::{self, report},
    health, link, next,
    plan::story::Story,
    roadmap, take,
    tree::Issue,
};
use serde_json::Value;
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
fn a_task_names_its_source_experiment() {
    assert_eq!(
        experiment::source_of("Source: experiment #1700\n\ntext"),
        Some(1700)
    );
    assert_eq!(experiment::source_of("source experiment 3"), None);
}

#[test]
fn an_experiment_gets_one_worktree_per_idea_with_its_rules_off_and_running_again_finds_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Game");
    std::fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| crate::ship::git::git(&root, args).unwrap();
    git(&["init", "-q", "-b", "task/1-x"]);
    for (key, value) in [
        ("user.name", "t"),
        ("user.email", "t@t"),
        ("commit.gpgsign", "false"),
    ] {
        git(&["config", key, value]);
    }
    git(&["commit", "-q", "--allow-empty", "-m", "base"]);
    git(&["update-ref", "refs/remotes/origin/dev", "HEAD"]);
    assert!(!experiment::here(&root));
    let one = experiment::worktree(&root, "exp/7-cells").unwrap();
    let two = experiment::worktree(&root, "exp/7-groups").unwrap();
    assert!(one.ends_with("Game-exp-7-cells") && two.ends_with("Game-exp-7-groups"));
    assert!(experiment::here(&one) && experiment::here(&two));
    assert_eq!(experiment::worktree(&two, "exp/7-cells").unwrap(), one);
    git(&["worktree", "remove", one.to_str().unwrap()]);
    let again = experiment::worktree(&root, "exp/7-cells").unwrap();
    assert!(experiment::here(&again), "the branch outlives its worktree");
    std::fs::remove_dir_all(&again).unwrap();
    let back = experiment::worktree(&root, "exp/7-cells").unwrap();
    assert!(
        experiment::here(&back),
        "a folder removed by hand comes back"
    );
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
    let mut exp = issue(7, "Experiment", Some(1), "In progress");
    exp.assignees = vec!["me".into()];
    let tree = [exp, issue(8, "Task", Some(1), "Backlog")];
    let never = |_: &str, _: &Value| -> take::Result<Value> { Err("no call".into()) };
    let error = take::take(&never, &tree, ("o", "r"), 7).unwrap_err();
    assert!(
        error.contains("make experiment ISSUE=7") && error.contains("nothing was changed"),
        "{error}"
    );
    let error = experiment::find(&tree, 8).unwrap_err();
    assert!(error.contains("make take ISSUE=8"), "{error}");
    assert!(experiment::find(&tree, 9).is_err());
    assert_eq!(
        experiment::find(&tree, 7).unwrap().number,
        7,
        "one already running takes another idea"
    );
}

#[test]
fn next_ranks_experiments_like_tasks_and_names_their_command() {
    let mut exp = issue(7, "Experiment", Some(1), "Todo");
    exp.fields.insert("Priority".into(), "P0".into());
    let task = issue(8, "Task", Some(1), "Todo");
    let issues = [task, exp];
    let ranked: Vec<u64> = next::rank(&issues, 0).iter().map(|i| i.number).collect();
    assert_eq!(ranked, [7, 8]);
    assert_eq!(next::hint(&issues[1]), "make experiment ISSUE=7");
    assert_eq!(next::hint(&issues[0]), "make take ISSUE=8");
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
fn the_gardener_lists_quiet_experiments_and_idle_adoptions() {
    let mut quiet = issue(9, "Experiment", Some(1), "In progress");
    quiet.activity = "2026-11-01T10:00:00Z".into();
    let mut idle = issue(10, "Task", Some(1), "Todo");
    (idle.from_experiment, idle.created) = (Some(7), "2026-11-20T00:00:00Z".into());
    let mut recent = issue(11, "Task", Some(1), "Todo");
    (recent.from_experiment, recent.created) = (Some(7), "2026-12-08T00:00:00Z".into());
    let mut started = issue(12, "Task", Some(1), "In progress");
    (started.from_experiment, started.created) = (Some(7), "2026-11-20T00:00:00Z".into());
    let body = health::render(&[quiet, idle, recent, started], NOW);
    let section = |title: &str| {
        let start = body
            .find(&format!("## {title}"))
            .unwrap_or_else(|| panic!("{body}"));
        body[start..].split("\n## ").next().unwrap().to_owned()
    };
    assert!(
        section("Taken or In progress work").contains("#9 "),
        "{body}"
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

const REPORT: &str = "## Idea\n\nSmaller cells.\n\n## Result\n\nticks 8.1 -> 9.4 (+16%)\n\n## Evidence\n\nevidence/exp-7/counters.json\n";

#[test]
fn a_report_needs_its_three_sections_and_a_number() {
    assert!(report::problems(REPORT).is_empty());
    let problems = report::problems("## Idea\n\n\n## Result\n\nit was faster\n").join("\n");
    for needle in [
        "`## Idea` is empty",
        "`## Evidence` is missing",
        "holds no number",
    ] {
        assert!(problems.contains(needle), "{needle}\n{problems}");
    }
    assert!(report::Decision::parse("maybe").is_err());
}

type Calls = Vec<(Vec<String>, Option<String>)>;

/// What `make report` says, asks of `gh` and files, when the issue's comments are `seen`.
fn run(
    decision: report::Decision,
    seen: &str,
    goal: Option<(u64, String)>,
) -> Result<(Vec<String>, Calls, Vec<String>), String> {
    let mut issue = issue(7, "Experiment", Some(2), "In progress");
    issue.fields.insert("Area".into(), "scale".into());
    let input = report::Input {
        experiment: &Story {
            issue,
            body: String::new(),
            open: true,
            goal,
        },
        report: REPORT,
        decision,
        head: "0123456789abcdef0123456789abcdef01234567",
        tag: "exp/7-0123456789ab",
        tag_url: "https://github.com/o/r/tree/exp/7-0123456789ab",
    };
    let calls = RefCell::new(Calls::new());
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
    let said = report::publish(&gh, &file, &input)?;
    Ok((said, calls.into_inner(), filed.into_inner()))
}

fn goal() -> Option<(u64, String)> {
    Some((2, "Scale".into()))
}

#[test]
fn adopting_files_one_ordinary_task_and_leaves_the_experiment_open() {
    let (said, calls, filed) = run(report::Decision::Adopt, "{}", goal()).unwrap();
    let doc = &filed[0];
    for needle in [
        "Land: Smaller cells.\ntype: Task\nparent: #2\narea: scale\nsource: agent\nstatus: Todo\n",
        "\nSource: experiment #7\n",
        "`exp/7-0123456789ab`",
        "ordinary task with the normal rigour",
        "ticks 8.1 -> 9.4",
    ] {
        assert!(doc.contains(needle), "{needle}\n{doc}");
    }
    assert!(!doc.contains("duel"), "{doc}");
    link::split(doc).unwrap();
    assert_eq!(calls.len(), 2, "read, comment, never close: {calls:?}");
    let body = calls[1].1.clone().unwrap();
    assert!(
        body.starts_with("**Decision: adopt** (lands with #99)"),
        "{body}"
    );
    assert!(said.iter().any(|s| s == "filed #99"));
    let orphan = run(report::Decision::Adopt, "{}", None).unwrap_err();
    assert!(orphan.contains("no Story or Goal"), "{orphan}");
}

#[test]
fn the_other_decisions_file_nothing_and_a_second_run_does_not_comment_again() {
    for decision in [report::Decision::Reject, report::Decision::Inconclusive] {
        let (_, calls, filed) = run(decision, "{}", None).unwrap();
        assert!(filed.is_empty());
        let body = calls[1].1.clone().unwrap();
        assert!(body.starts_with(&format!("**Decision: {}**\n", decision.word())));
        let (said, again, _) = run(decision, &body, None).unwrap();
        assert!(said[0].contains("already has this report"));
        assert_eq!(again.len(), 1, "read only");
        let (_, other, _) = run(report::Decision::Adopt, &body, goal()).unwrap();
        assert_eq!(
            other.len(),
            2,
            "a new decision at the same commit is posted"
        );
    }
}
