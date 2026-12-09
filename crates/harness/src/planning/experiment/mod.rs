//! Experiments (docs/planning.md#experiments): a timeboxed question answered by code that may never
//! merge. `make experiment ISSUE=N` takes it on an `exp/N-<slug>` branch (never shipped), `make
//! report` posts what it found and decides ([`report`]). `make ship` refuses an `exp/` branch, and
//! an adopted Task ships with `SHIP_NO_DUEL=experiment #N` and a test file ([`guard`]).
pub(crate) mod guard;
pub(crate) mod report;

use super::{plan::check, stale, take, tree};
use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The hours a Timebox section states: `6 hours`, `6h`, `2 days`, or a bare number.
pub(crate) fn hours_in(text: &str) -> Option<u64> {
    let digits: String = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    let hours = digits.parse::<u64>().ok().filter(|h| *h > 0)?;
    Some(if text.to_ascii_lowercase().contains("day") {
        hours * 24
    } else {
        hours
    })
}

/// The Timebox of an issue body, in hours.
pub(crate) fn timebox_hours(body: &str) -> Option<u64> {
    check::section(body, "Timebox").and_then(|t| hours_in(&t))
}

/// The experiment a body names with a line `Source: experiment #N`.
pub(crate) fn source_of(body: &str) -> Option<u64> {
    body.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("Source: experiment #")?;
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

/// What to do to get CI numbers for `branch` without a pull request.
pub(crate) fn ci_howto(branch: &str) -> String {
    format!(
        "numbers without a pull request:\n  git push -u origin {branch}\n  gh workflow run ci.yml --ref {branch}\n  gh run list --workflow ci.yml --branch {branch} --limit 1\n\
A dispatch of a branch other than dev or main selects its jobs like a pull request into dev: against the merge base of the head with origin/dev, at the pr cadence (docs/post-push.md). \
No pull request exists, so no performance comment is posted: read the job logs and artifacts (`gh run view <id> --log`, `gh run download <id>`) or measure locally (`make save-replay-counter-check`). \
When done: make report ISSUE=<n> REPORT=<file> DECISION=adopt|reject|inconclusive"
    )
}

/// The local branches of experiment `number`.
fn local_branches(root: &Path, number: u64) -> Vec<String> {
    let pattern = format!("exp/{number}-*");
    crate::ship::git::git(
        root,
        &["branch", "--list", &pattern, "--format=%(refname:short)"],
    )
    .map(|out| out.lines().map(str::to_owned).collect())
    .unwrap_or_default()
}

/// `make experiment ISSUE=N`: takes the Experiment (as `make take` does a Task) and switches to its
/// `exp/N-<slug>` branch; with the branch already there it only switches back.
pub(crate) fn command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err("make experiment is the main session's: it assigns and moves issues".into());
    }
    let number = std::env::var("EXPERIMENT_ISSUE")
        .ok()
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("make experiment ISSUE=<number>")?;
    let issues = tree::load(root, true)?;
    let git = |args: &[&str]| crate::ship::git::git(root, args);
    if let Some(branch) = local_branches(root, number).first()
        && issues
            .iter()
            .any(|i| i.number == number && i.kind == "Experiment")
    {
        git(&["switch", branch])?;
        println!("make experiment: back on {branch}\n{}", ci_howto(branch));
        return Ok(());
    }
    let (owner, name) = super::repository(root)?;
    stale::command_guard(root, &issues, number, "experiment")?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let branch = take::take_as(&graphql, &issues, (&owner, &name), number, true)?;
    git(&["switch", "-c", &branch])?;
    println!(
        "make experiment: #{number} is yours, In progress.\nbranch: {branch} (never shipped: experiments report, they do not ship)\n{}",
        ci_howto(&branch)
    );
    Ok(())
}
