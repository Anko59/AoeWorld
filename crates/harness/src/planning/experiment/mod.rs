//! Experiments (docs/planning.md#experiments): the normal lane for research. An Experiment issue
//! holds an objective, a metric, ideas and past failures. `make experiment ISSUE=N` opens a
//! worktree on an `exp/N-<idea>` branch, where the test, review, size and end-of-turn rules are off
//! ([`here`]) and which never ships ([`guard`]); `make report` posts what an idea gave ([`report`]).
pub(crate) mod guard;
pub(crate) mod report;

use super::{take, tree, tree::Issue};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// What an experiment's session is told, by `make experiment` and at session start.
pub(crate) const RULES: &str = "\
This is an experiment (docs/planning.md#experiments). You are in charge: the ideas, their order and the method are yours.
Off on this branch: required tests, review, file sizes, formatting, and the checks at commit and at the end of a turn.
Still on: never push; no recordings or saves in Git (keep them outside, give the path); no run that can exhaust the machine's memory; never bypass a hook; compile through the Make targets.
Judge by the game's own numbers, before and after: `make quality-metrics` (outcomes), `make save-replay-counter-check` (instructions per tick on a recorded save).
For each idea that gave an answer: commit, then `make report ISSUE=<n> REPORT=<file> DECISION=adopt|reject|inconclusive`. The Experiment stays open for the next idea.";

/// Whether the checkout at `root` is on an experiment branch.
pub(crate) fn here(root: &Path) -> bool {
    crate::ship::git::git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .is_ok_and(|branch| branch.starts_with(guard::PREFIX))
}

/// The experiment a body names with a line `Source: experiment #N`.
pub(crate) fn source_of(body: &str) -> Option<u64> {
    body.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Source: experiment #")?;
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

/// The open Experiment `number` of the tree.
pub(crate) fn find(issues: &[Issue], number: u64) -> Result<&Issue> {
    match issues.iter().find(|i| i.number == number) {
        Some(issue) if issue.kind == "Experiment" => Ok(issue),
        Some(_) => Err(format!(
            "make experiment: #{number} is not an Experiment: make take ISSUE={number}"
        )),
        None => Err(format!("make experiment: #{number} is not an open issue")),
    }
}

/// The worktree of `branch`: the one it is checked out in, else a new one beside the main checkout,
/// from `origin/dev` when the branch is new.
pub(crate) fn worktree(root: &Path, branch: &str) -> Result<PathBuf> {
    let git = |args: &[&str]| crate::ship::git::git(root, args);
    let wanted = format!("branch refs/heads/{branch}");
    // A folder removed by hand leaves an entry that leads nowhere.
    git(&["worktree", "prune"])?;
    let mut at = None;
    for line in git(&["worktree", "list", "--porcelain"])?.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            at = Some(PathBuf::from(path));
        } else if line == wanted {
            return at.ok_or("git worktree list names no path".into());
        }
    }
    let common = crate::hooks::common_directory(root).map_err(|e| e.to_string())?;
    let main = common.parent().ok_or("no main checkout")?;
    let name = main.file_name().unwrap_or_default().to_string_lossy();
    let path = main.with_file_name(format!("{name}-{}", branch.replace('/', "-")));
    let to = path.to_str().ok_or("the worktree path is not UTF-8")?;
    if git(&[
        "rev-parse",
        "--verify",
        "--quiet",
        &format!("refs/heads/{branch}"),
    ])
    .is_ok()
    {
        git(&["worktree", "add", to, branch])?;
    } else {
        // Best effort: offline, the last fetched dev is the base.
        let _ = git(&["fetch", "--quiet", "origin", "dev"]);
        git(&[
            "worktree",
            "add",
            "--no-track",
            "-b",
            branch,
            to,
            "origin/dev",
        ])?;
    }
    Ok(path)
}

/// `make experiment ISSUE=N [IDEA='a few words']`: the worktree of the idea (the issue's title
/// without one), the issue assigned and In progress. Several ideas of one Experiment may run at
/// once, and running it again leads back to the same worktree.
pub(crate) fn command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err("make experiment is the main session's: it assigns and moves issues".into());
    }
    let number = std::env::var("EXPERIMENT_ISSUE")
        .ok()
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("make experiment ISSUE=<number> [IDEA='a few words']")?;
    let issues = tree::load(root, true)?;
    let issue = find(&issues, number)?;
    let idea = std::env::var("IDEA").ok().filter(|i| !i.trim().is_empty());
    let branch = take::branch_in("exp", number, idea.as_deref().unwrap_or(&issue.title));
    let path = worktree(root, &branch)?;
    let (owner, name) = super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let ids = graphql(
        take::IDS,
        &json!({"owner": owner, "name": name, "number": number}),
    )?;
    for (mutation, variables) in take::mutations(&ids)? {
        graphql(&mutation, &variables)?;
    }
    println!(
        "make experiment: #{number} is In progress.\nworktree: {}\nbranch: {branch}\n{RULES}",
        path.display()
    );
    Ok(())
}
