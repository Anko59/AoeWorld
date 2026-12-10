//! The nightly gardener, `make roadmap-health` (docs/planning.md#health): reads
//! the planning tree in one query and rewrites one issue, titled "Roadmap
//! health", in place with what needs a person: stories that stalled, stories
//! whose branch merged and wait for a check, tasks and bugs outside the tree,
//! goals without a metric, taken work that went quiet, and the open work per
//! goal by status. It creates the issue once, as a Task with no parent. Its one other write: a
//! Story whose sub-issues are all closed is set Done and closed ([`finish`]).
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

/// Experiments In progress for longer than their Timebox: the report is overdue.
fn overdue_experiments(issues: &[Issue], now: i64) -> Vec<String> {
    issues
        .iter()
        .filter(|i| i.kind == "Experiment" && i.status == "In progress")
        .filter_map(|i| {
            let hours = i.timebox_hours?;
            let spent = (now - epoch_seconds(&i.taken_at)?).div_euclid(3_600);
            (spent > i64::try_from(hours).unwrap_or(i64::MAX)).then(|| {
                line(i, &format!(" (Timebox {hours} h, taken {spent} h ago, no report: make report ISSUE={})", i.number))
            })
        })
        .collect()
}

/// Adopted experiments whose Story or Task is still Todo or Backlog after [`QUIET_DAYS`] days.
fn idle_adoptions(issues: &[Issue], now: i64) -> Vec<String> {
    issues
        .iter()
        .filter(|i| matches!(i.kind.as_str(), "Story" | "Task"))
        .filter(|i| matches!(i.status.as_str(), "Todo" | "Backlog" | ""))
        .filter_map(|i| {
            let n = i.from_experiment?;
            let days = quiet(&i.created, now)?;
            Some(line(
                i,
                &format!(
                    " ({}, adopted from experiment #{n}, filed {days} days ago)",
                    if i.status.is_empty() {
                        "no status"
                    } else {
                        &i.status
                    }
                ),
            ))
        })
        .collect()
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
    // An Experiment with a Timebox is judged by it (overdue_experiments), not by quiet days.
    let taken = issues
        .iter()
        .filter(|i| !matches!(i.kind.as_str(), "Goal" | "Story"))
        .filter(|i| i.kind != "Experiment" || i.timebox_hours.is_none())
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
    let overdue = overdue_experiments(issues, now);
    let adopted = idle_adoptions(issues, now);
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
        list("Experiments In progress past their Timebox, with no report", overdue),
        list(
            &format!("Adopted experiments whose Story or Task is still Todo or Backlog after {QUIET_DAYS} days"),
            adopted,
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

/// Open Stories with sub-issues that are all closed: the last merged child finished them.
pub(crate) fn finished(issues: &[Issue]) -> Vec<&Issue> {
    issues
        .iter()
        .filter(|i| i.kind == "Story" && i.children.0 > 0 && i.children.0 == i.children.1)
        .collect()
}

const FINISH_READ: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    planningStatuses(first: 20) { nodes { id name } }
    issue(number: $number) { id state subIssues(first: 100) { nodes { number title state } } }
  }
}";
const DONE: &str = "mutation($issueId: ID!, $statusId: ID!) { setIssueStatus(input: {issueId: $issueId, statusId: $statusId}) { clientMutationId } }";
const CLOSE: &str = "mutation($issueId: ID!) { closeIssue(input: {issueId: $issueId, stateReason: COMPLETED}) { clientMutationId } }";
const COMMENT: &str = "mutation($subjectId: ID!, $body: String!) { addComment(input: {subjectId: $subjectId, body: $body}) { clientMutationId } }";

/// Moves `story` to Done, closes it as completed and lists its children in a comment. It reads
/// the Story again and does nothing unless it is open with every child closed, so a rerun after a
/// partial failure repeats nothing that happened. Returns whether it closed.
pub(crate) fn finish(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    (owner, name): (&str, &str),
    story: &Issue,
) -> Result<bool> {
    let read = graphql(
        FINISH_READ,
        &json!({"owner": owner, "name": name, "number": story.number}),
    )?;
    let node = read
        .pointer("/data/repository/issue")
        .ok_or("the Story was not found")?;
    let children: Vec<&Value> = node
        .pointer("/subIssues/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let closed = |c: &&Value| c.get("state").and_then(Value::as_str) == Some("CLOSED");
    if node.get("state").and_then(Value::as_str) != Some("OPEN")
        || children.is_empty()
        || !children.iter().all(closed)
    {
        return Ok(false);
    }
    let id = node
        .get("id")
        .and_then(Value::as_str)
        .ok_or("no issue id")?;
    let done = read
        .pointer("/data/repository/planningStatuses/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|s| s.get("name").and_then(Value::as_str) == Some("Done"))
        .and_then(|s| s.get("id")?.as_str())
        .ok_or("the repository has no Done status")?;
    graphql(DONE, &json!({"issueId": id, "statusId": done}))?;
    graphql(CLOSE, &json!({"issueId": id}))?;
    let listed: Vec<String> = children
        .iter()
        .map(|c| {
            let title = c.get("title").and_then(Value::as_str).unwrap_or("");
            let number = c.get("number").and_then(Value::as_u64).unwrap_or(0);
            format!("- #{number} {}", title.replace('@', "@\u{200b}"))
        })
        .collect();
    let body = format!(
        "Every sub-issue is closed, so the roadmap-health gardener moved this Story to Done and closed it as completed (docs/planning.md#health). Reopen it if its ask is not met.\n\n{}",
        listed.join("\n")
    );
    graphql(COMMENT, &json!({"subjectId": id, "body": body}))?;
    Ok(true)
}

/// `make roadmap-health`: one read of the tree, [`finish`] for each finished Story, one edit.
pub(crate) fn command(root: &std::path::Path) -> Result<()> {
    let mut issues = super::tree::load_health(root)?;
    let (owner, name) = super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let mut closed = Vec::new();
    for story in finished(&issues) {
        match finish(&graphql, (&owner, &name), story) {
            Ok(true) => closed.push(story.number),
            Ok(false) => {}
            Err(error) => eprintln!(
                "roadmap-health: Story #{} not closed ({error})",
                story.number
            ),
        }
    }
    issues.retain(|i| !closed.contains(&i.number));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let body = render(&issues, now);
    let done = publish(&graphql, &issues, (&owner, &name), &body)?;
    println!("roadmap-health: {done}; closed finished Stories {closed:?}");
    Ok(())
}
