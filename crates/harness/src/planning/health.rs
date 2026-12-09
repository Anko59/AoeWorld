//! The nightly gardener, `make roadmap-health` (docs/planning.md#health): reads
//! the planning tree in one query and rewrites one issue, titled "Roadmap
//! health", in place with what needs a person: stories that stalled, stories
//! whose branch merged and wait for a check, tasks and bugs outside the tree,
//! goals without a metric, taken work that went quiet, and the open work per
//! goal by status. It creates the issue once, as a Task with no parent.
use super::tree::Issue;
use crate::perf_comment::epoch_seconds;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The title the gardener finds its issue by (exact match).
pub(crate) const TITLE: &str = "Roadmap health";
/// Days of quiet after which taken work is reported.
const QUIET_DAYS: i64 = 7;
/// Rows per list; the rest is counted.
const ROWS: usize = 40;
const STATUSES: [&str; 4] = ["Backlog", "Todo", "In progress", "In review"];

fn days_since(at: &str, now: i64) -> Option<i64> {
    Some((now - epoch_seconds(at)?).div_euclid(86_400))
}

fn quiet(at: &str, now: i64) -> Option<i64> {
    days_since(at, now).filter(|d| *d >= QUIET_DAYS)
}

/// A title safe in a comment-less issue body: no mention pings.
fn line(issue: &Issue, extra: &str) -> String {
    let title = issue.title.replace('@', "@\u{200b}");
    format!("- #{} {title}{extra}", issue.number)
}

fn list(title: &str, rows: Vec<String>) -> String {
    let mut out = format!("## {title} ({})\n\n", rows.len());
    if rows.is_empty() {
        out.push_str("none\n");
    }
    for row in rows.iter().take(ROWS) {
        out.push_str(row);
        out.push('\n');
    }
    if rows.len() > ROWS {
        out.push_str(&format!("- and {} more\n", rows.len() - ROWS));
    }
    out
}

/// The goal an issue hangs under, through its parents.
fn goal<'a>(issue: &'a Issue, by_number: &'a BTreeMap<u64, &'a Issue>) -> Option<&'a Issue> {
    let mut at = issue;
    for _ in 0..10 {
        if at.kind == "Goal" {
            return Some(at);
        }
        at = by_number.get(&at.parent?)?;
    }
    None
}

/// The body of the health issue for `issues`, read at `now` (Unix seconds).
pub(crate) fn render(issues: &[Issue], now: i64) -> String {
    let by_number: BTreeMap<u64, &Issue> = issues.iter().map(|i| (i.number, i)).collect();
    let ours = |i: &&Issue| i.title != TITLE;
    let stalled = issues
        .iter()
        .filter(|i| i.kind == "Story" && i.status == "In progress" && i.children.0 == i.children.1)
        .filter_map(|i| {
            Some(line(
                i,
                &format!(" (quiet {} days)", quiet(&i.updated, now)?),
            ))
        })
        .collect();
    let to_check = issues
        .iter()
        .filter(|i| i.kind == "Story" && i.merged_check)
        .map(|i| line(i, ""))
        .collect();
    let orphans = issues
        .iter()
        .filter(ours)
        .filter(|i| matches!(i.kind.as_str(), "Task" | "Bug") && i.parent.is_none())
        .map(|i| line(i, &format!(" ({})", i.kind)))
        .collect();
    let no_metric = issues
        .iter()
        .filter(|i| i.kind == "Goal" && i.fields.get("Metric").is_none_or(|m| m.trim().is_empty()))
        .map(|i| line(i, ""))
        .collect();
    let taken = issues
        .iter()
        .filter(|i| !matches!(i.kind.as_str(), "Goal" | "Story"))
        .filter(ours)
        .filter(|i| !i.assignees.is_empty() || i.status == "In progress")
        .filter_map(|i| {
            let days = quiet(&i.activity, now)?;
            Some(line(
                i,
                &format!(
                    " ({}; no branch or pull request activity for {days} days)",
                    if i.assignees.is_empty() {
                        "In progress".to_owned()
                    } else {
                        i.assignees.join(", ")
                    }
                ),
            ))
        })
        .collect();
    let mut counts: BTreeMap<u64, [u64; 5]> = BTreeMap::new();
    for issue in issues.iter().filter(ours).filter(|i| i.kind != "Goal") {
        if let Some(goal) = goal(issue, &by_number) {
            let slot = STATUSES
                .iter()
                .position(|s| *s == issue.status)
                .unwrap_or(4);
            counts.entry(goal.number).or_default()[slot] += 1;
        }
    }
    let mut table = String::from(
        "## Open work per goal\n\n| Goal | Backlog | Todo | In progress | In review | No status |\n|---|---|---|---|---|---|\n",
    );
    for goal in issues.iter().filter(|i| i.kind == "Goal") {
        let c = counts.get(&goal.number).copied().unwrap_or_default();
        table.push_str(&format!(
            "| #{} {} | {} | {} | {} | {} | {} |\n",
            goal.number,
            goal.title.replace('@', "@\u{200b}").replace('|', "/"),
            c[0],
            c[1],
            c[2],
            c[3],
            c[4]
        ));
    }
    let date = crate::ci_report::calendar::iso(now);
    [
        format!(
            "The gardener of the planning tree ([docs/planning.md](https://github.com/Anko59/AoeWorld/blob/dev/docs/planning.md#health)) rewrites this issue every night, from one read of the open issues (last at {date}). Do not comment here.\n"
        ),
        list(
            &format!("Stories In progress with no open child, quiet {QUIET_DAYS}+ days"),
            stalled,
        ),
        list("Stories whose branch merged: check the ask, then close", to_check),
        list("Tasks and Bugs with no parent", orphans),
        list("Goals without a Metric", no_metric),
        list(
            &format!("Taken or In progress work with no branch or pull request activity in {QUIET_DAYS} days"),
            taken,
        ),
        table,
    ]
    .join("\n")
}

const CREATE_IDS: &str = "query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) { id issueTypes(first: 25) { nodes { id name } } }
}";
const CREATE: &str = "mutation($repositoryId: ID!, $title: String!, $body: String!, $issueTypeId: ID!) { createIssue(input: {repositoryId: $repositoryId, title: $title, body: $body, issueTypeId: $issueTypeId}) { issue { number url } } }";
const EDIT: &str = "mutation($id: ID!, $body: String!) { updateIssue(input: {id: $id, body: $body}) { issue { number url } } }";

/// Edits the health issue found in `issues`, or creates it as a Task with no
/// parent; returns what it did.
pub(crate) fn publish(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    issues: &[Issue],
    (owner, name): (&str, &str),
    body: &str,
) -> Result<String> {
    if let Some(found) = issues.iter().find(|i| i.title == TITLE) {
        graphql(EDIT, &json!({"id": found.id, "body": body}))?;
        return Ok(format!("edited #{}", found.number));
    }
    let ids = graphql(CREATE_IDS, &json!({"owner": owner, "name": name}))?;
    let repository = ids
        .pointer("/data/repository/id")
        .ok_or("the repository was not found")?;
    let task = ids
        .pointer("/data/repository/issueTypes/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|t| t.get("name").and_then(Value::as_str) == Some("Task"))
        .and_then(|t| t.get("id"))
        .ok_or("the repository has no issue type Task: run make planning-setup")?;
    let made = graphql(
        CREATE,
        &json!({"repositoryId": repository, "title": TITLE, "body": body, "issueTypeId": task}),
    )?;
    let number = made
        .pointer("/data/createIssue/issue/number")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok(format!("created #{number}"))
}

/// `make roadmap-health`: one read of the tree, one edit.
pub(crate) fn command(root: &std::path::Path) -> Result<()> {
    let issues = super::tree::load_health(root)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let body = render(&issues, now);
    let (owner, name) = super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let done = publish(&graphql, &issues, (&owner, &name), &body)?;
    println!("roadmap-health: {done}");
    Ok(())
}
