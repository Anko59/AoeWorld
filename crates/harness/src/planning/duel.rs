//! `make duel DUEL_ISSUE=N` (docs/planning.md#duel): the duel's task text is composed from the
//! Task and the reviewed plan of its Story. It is optional: `make ship` reads its notes only.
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

/// The duel's notes for the pull request's For AI section, read from the branch's trailers. The
/// duel is optional (docs/planning.md#duel): a branch without its commits ships the same way.
pub(crate) fn ship_notes(root: &Path, options: &crate::ship::Options) -> Result<Vec<String>> {
    let (_, merge_base) = crate::ship::git::base(root, &options.base, false)?;
    let mut notes = Vec::new();
    if trailers(root, &merge_base, "HEAD", "Harness-Phase")?
        .iter()
        .any(|p| p == "test-trim")
    {
        notes.push("Duel: the tests were trimmed (`Harness-Phase: test-trim`).".to_owned());
    }
    for fold in trailers(root, &merge_base, "HEAD", "Duel-Fold")? {
        notes.push(format!("Test fold (assertions kept): {fold}"));
    }
    Ok(notes)
}
