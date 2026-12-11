//! `make duel DUEL_ISSUE=N` (docs/planning.md#duel): the duel's task text is composed from the
//! Task and the reviewed plan of its Story, and `make ship` asks for the duel's commits.
use super::{
    plan::{
        body, check, conform, hold,
        story::{self, Story},
    },
    take,
    tree::{self, Issue},
};
use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

const PHASES: [&str; 2] = ["tests", "implementation"];

/// The label the owner puts on a Story or Task whose game code ships without the duel's commits
/// or a plan hold (owner, 2026-12-11: the strongest model "should be able to choose its
/// direction" and not duel tasks planned by a weaker one). The review, CI, the required
/// checks and [`older_than_issue`] still apply.
pub(crate) const FREE_LANE: &str = "free-lane";

/// Whether `issue` is an open Story or Task the owner put in the free lane ([`FREE_LANE`]).
pub(crate) fn free_lane(issue: &Issue) -> bool {
    matches!(issue.kind.as_str(), "Story" | "Task") && issue.labels.iter().any(|l| l == FREE_LANE)
}

/// The command that duels issue `number`, with the calling runtime when it is known.
pub(crate) fn hint(number: u64) -> String {
    let runtime = crate::ship::detect_runtime(&|key| std::env::var(key).ok())
        .unwrap_or_else(|| "<runtime>".to_owned());
    format!("make duel DUEL_ISSUE={number} DUEL_RUNTIME={runtime}")
}

/// Why `issue` cannot be dueled, if it cannot: a Goal, a Story with Tasks, or work held by its
/// Story's plan ([`hold::hold`]: no passing review, or the owner's veto).
pub(crate) fn refusal(issue: &Issue, issues: &[Issue]) -> Option<String> {
    let number = issue.number;
    match issue.kind.as_str() {
        "Goal" => return Some(format!("#{number} is a Goal: duel one of its Tasks")),
        "Experiment" => {
            return Some(format!(
                "#{number} is an Experiment: it has no duel, make experiment ISSUE={number}"
            ));
        }
        "Story" if issue.children.0 > 0 => {
            return Some(format!("#{number} is a Story with Tasks: duel one of them"));
        }
        "Story" if hold::needs_plan(issue) => {
            return Some(format!(
                "#{number} is a big Story: plan it (make plan STORY={number}) and split it into Tasks"
            ));
        }
        _ => {}
    }
    hold::hold(issue, issues)
}

/// The first line of the duel's commits: the title, at most 72 characters.
fn headline(title: &str) -> String {
    let title = title.trim();
    if title.chars().count() <= 72 {
        return title.to_owned();
    }
    let prefix: String = title.chars().take(71).collect();
    let end = prefix.rfind(char::is_whitespace).unwrap_or(prefix.len());
    format!("{}…", prefix[..end].trim_end())
}

/// The duel task for `task`: its title, its body, then its Story's title, success measure and
/// reviewed plan.
pub(crate) fn compose(task: &Story, parent: Option<&Story>) -> Result<String> {
    let mut out = format!("{}\n\n{}\n", headline(&task.issue.title), task.body.trim());
    let Some(parent) = parent else {
        return Ok(out);
    };
    out.push_str(&format!(
        "\n## Story #{}: {}\n",
        parent.issue.number,
        parent.issue.title.trim()
    ));
    match body::extract(&parent.body) {
        Some(plan) => {
            let measure = check::section(&plan, "Success measure").unwrap_or_default();
            out.push_str(&format!(
                "\n### Success measure\n\n{measure}\n\n### Reviewed plan\n\n{plan}\n"
            ));
        }
        None if hold::needs_plan(&parent.issue) => {
            return Err(format!(
                "make duel: the body of #{} holds no plan",
                parent.issue.number
            ));
        }
        None => out.push_str(&format!("\n{}\n", body::without(&parent.body))),
    }
    Ok(out)
}

/// A clean branch for the task: on the default branch (or detached) it creates or switches to
/// `task/N-slug` and takes the issue; on any other branch nothing moves.
fn ensure_branch(
    root: &Path,
    issue: &Issue,
    issues: &[Issue],
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    repository: (&str, &str),
) -> Result<()> {
    let current = crate::ship::git::branch(root).ok();
    if current
        .as_deref()
        .is_some_and(|b| !crate::ship::git::protected(b))
    {
        return Ok(());
    }
    if issue.kind != "Story" {
        match take::refusal(issue) {
            None => {
                take::take(graphql, issues, repository, issue.number)?;
            }
            Some(why) if !issue.blocked_by.is_empty() => {
                return Err(format!("make duel: {why}"));
            }
            Some(why) => eprintln!("make duel: not marked In progress: {why}"),
        }
    }
    let branch = take::branch(issue.number, &issue.title);
    let git = |args: &[&str]| crate::ship::git::git(root, args);
    let exists = git(&[
        "rev-parse",
        "--verify",
        "--quiet",
        &format!("refs/heads/{branch}"),
    ])
    .is_ok();
    let args: Vec<&str> = if exists {
        vec!["switch", &branch]
    } else {
        vec!["switch", "-c", &branch]
    };
    git(&args)?;
    eprintln!("make duel: on branch {branch}");
    Ok(())
}

/// `make duel DUEL_ISSUE=N`: writes `.cache/duel/issue-N.md` and returns its path.
pub(crate) fn prepare(root: &Path) -> Result<String> {
    let number = std::env::var("DUEL_ISSUE")
        .ok()
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("DUEL_ISSUE=<number of a Task>")?;
    let issues = tree::load(root, true)?;
    let issue = issues
        .iter()
        .find(|i| i.number == number)
        .ok_or(format!("make duel: #{number} is not an open issue"))?;
    if let Some(why) = refusal(issue, &issues) {
        return Err(format!("make duel: {why}"));
    }
    // A taken issue passed the check at `make take`.
    if issue.assignees.is_empty() && issue.status != "In progress" {
        super::stale::command_guard(root, &issues, number, "duel")?;
    }
    let (owner, name) = super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let read = |n: u64| story::read(&graphql, (&owner, &name), n);
    let parent = match conform::story_of(&issues, number) {
        Some(n) => Some(read(n)?),
        None => None,
    };
    let text = compose(&read(number)?, parent.as_ref())?;
    ensure_branch(root, issue, &issues, &graphql, (&owner, &name))?;
    let path = format!(".cache/duel/issue-{number}.md");
    std::fs::create_dir_all(root.join(".cache/duel")).map_err(|e| e.to_string())?;
    std::fs::write(root.join(&path), text).map_err(|e| format!("{path}: {e}"))?;
    eprintln!("make duel: task of #{number} written to {path}");
    Ok(path)
}

/// What `make ship` says of the duel for a change of game code: the notes for the pull
/// request's For AI section, or the refusal. `phases` are the `Harness-Phase` trailers of the
/// branch's commits. Only the owner's [`FREE_LANE`] label skips it.
pub(crate) fn judge(issue: u64, phases: &[String]) -> Result<Vec<String>> {
    let has = |p: &str| phases.iter().any(|x| x == p);
    let missing: Vec<&str> = PHASES.iter().copied().filter(|p| !has(p)).collect();
    if !missing.is_empty() {
        return Err(format!(
            "ship: the change edits game code for #{issue}, and the branch has no commit with `Harness-Phase: {}`. Run `{}` on a clean branch (the tester and the implementer commit them), read the diff, then ship again. Only a Bug ships game code without the duel.",
            missing.join("` and `Harness-Phase: "),
            hint(issue)
        ));
    }
    Ok(if has("test-trim") {
        vec!["Duel: the tests were trimmed (`Harness-Phase: test-trim`).".to_owned()]
    } else {
        Vec::new()
    })
}

/// Where game code may ship from: a Bug, or an issue `make duel` accepts ([`refusal`]), which
/// then needs the duel's commits. `Ok(true)` wants the duel.
pub(crate) fn placement(issue: Option<&Issue>, issues: &[Issue], number: u64) -> Result<bool> {
    let Some(issue) = issue else {
        return Err(format!(
            "ship: the change edits game code, and #{number} is not an open issue of the roadmap tree (`make roadmap`): name a Bug or a Task"
        ));
    };
    if issue.kind == "Bug" {
        return Ok(false);
    }
    match refusal(issue, issues) {
        Some(why) => Err(format!("ship: the change edits game code: {why}")),
        None => Ok(true),
    }
}

/// Refuses a branch with a commit written before issue `issue` was filed (`created`, GitHub's
/// time; `authored`, the branch's author times in seconds, one per line): the issue and its plan
/// lead the code, a Story filed after a prototype does not. Author times survive a rebase or a
/// cherry-pick; a prototype whose code may not merge is an Experiment.
pub(crate) fn older_than_issue(issue: u64, created: &str, authored: &str) -> Result<()> {
    let Some(filed) = crate::perf_comment::epoch_seconds(created) else {
        return Ok(());
    };
    let oldest = authored
        .lines()
        .filter_map(|l| l.trim().parse::<i64>().ok())
        .min();
    match oldest {
        Some(at) if at < filed => Err(format!(
            "ship: the branch has a commit written {} minutes before #{issue} was filed: the issue and its plan come first. Code written before its issue was a prototype: record it as an Experiment (`make experiment`, `make report`), then duel the Task on a fresh branch off dev.",
            (filed - at) / 60
        )),
        _ => Ok(()),
    }
}

/// The values of the trailer `key` on the commits in `merge_base..head`.
pub(crate) fn trailers(
    root: &Path,
    merge_base: &str,
    head: &str,
    key: &str,
) -> Result<Vec<String>> {
    let log = crate::ship::git::git(
        root,
        &["log", "--format=%B", &format!("{merge_base}..{head}")],
    )?;
    let prefix = format!("{key}: ");
    Ok(log
        .lines()
        .filter_map(|l| l.strip_prefix(&prefix))
        .map(|p| p.trim().to_owned())
        .collect())
}

/// The notes as bullet lines for the For AI section.
pub(crate) fn notes_text(notes: &[String]) -> String {
    notes.iter().map(|n| format!("\n- {n}")).collect()
}

/// The author times of this branch's own commits: those above `merge_base` that no other Task
/// branch on origin (`task/*`, a duel's) holds. A branch stacked on an open parent without
/// `SHIP_BASE` carries the parent's commits, written before its own issue; they are judged with
/// the parent. A prototype or Experiment branch is not a Task branch, so code built on it counts. When every commit is
/// on another branch (a parent whose child is pushed), all of them count.
pub(crate) fn own_author_times(root: &Path, merge_base: &str) -> Result<String> {
    let range = format!("{merge_base}..HEAD");
    let all = crate::ship::git::git(root, &["log", "--format=%at", &range])?;
    let branch = crate::ship::git::branch(root).unwrap_or_default();
    let exclude = format!("--exclude=origin/{branch}");
    let own = crate::ship::git::git(
        root,
        &[
            "log",
            "--format=%at",
            &range,
            "--not",
            &exclude,
            "--remotes=origin/task/*",
        ],
    )?;
    Ok(if own.trim().is_empty() { all } else { own })
}

/// [`ship_check`] for the issue the shipping agent closes, if any.
pub(crate) fn ship_notes(root: &Path, options: &crate::ship::Options) -> Result<Vec<String>> {
    match options.contributor.as_ref().and_then(|c| c.issue) {
        Some(issue) => ship_check(root, issue, &options.base),
        None => Ok(Vec::new()),
    }
}

/// The `make ship` check: nothing to do unless the change edits game code
/// ([`crate::lanes::product_path`], whatever its lane); then the issue must be a Bug, or one
/// `make duel` accepts with the duel's commits on the branch, or a Story or Task in the
/// [`FREE_LANE`]. An unreadable tree refuses: the rule does not fail open.
pub(crate) fn ship_check(root: &Path, issue: u64, base: &str) -> Result<Vec<String>> {
    let (_, merge_base) = crate::ship::git::base(root, base, false)?;
    let (merge_base, head) = (merge_base.as_str(), "HEAD");
    let Some(path) = crate::lanes::product_path(root, merge_base, head)? else {
        return Ok(Vec::new());
    };
    let issues = tree::load(root, false).map_err(|error| {
        format!("ship: the change edits {path}, game code, and the issue tree could not be read ({error}); ship again when GitHub answers")
    })?;
    let found = issues.iter().find(|i| i.number == issue);
    let free = found.is_some_and(free_lane);
    if !free && !placement(found, &issues, issue)? {
        return Ok(Vec::new());
    }
    let authored = own_author_times(root, merge_base)?;
    let created = found.map_or("", |i| i.created.as_str());
    older_than_issue(issue, created, &authored)?;
    if free {
        return Ok(vec![format!(
            "Free lane: #{issue} carries `{FREE_LANE}`, so its game code ships without the duel's commits or a plan hold."
        )]);
    }
    let phases = trailers(root, merge_base, head, "Harness-Phase")?;
    let mut notes = judge(issue, &phases)?;
    for fold in trailers(root, merge_base, head, "Duel-Fold")? {
        notes.push(format!("Test fold (assertions kept): {fold}"));
    }
    Ok(notes)
}
