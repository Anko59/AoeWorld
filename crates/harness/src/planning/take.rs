//! `make take N` (docs/planning.md#take): a session starts task N. It assigns
//! the issue to the account `gh` uses, sets its status In progress, and prints
//! the branch name to work on. It refuses work that is not ready (blocked,
//! taken, done, or a Goal or Story), so two sessions never take the same task.
use super::tree::Issue;
use serde_json::{Value, json};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// Why `issue` may not be taken, if it may not.
pub(crate) fn refusal(issue: &Issue) -> Option<String> {
    if matches!(issue.kind.as_str(), "Goal" | "Story") {
        return Some(format!(
            "#{} is a {}: take one of its tasks",
            issue.number, issue.kind
        ));
    }
    if !issue.blocked_by.is_empty() {
        let by: Vec<String> = issue.blocked_by.iter().map(|n| format!("#{n}")).collect();
        return Some(format!("#{} is blocked by {}", issue.number, by.join(", ")));
    }
    if !issue.assignees.is_empty() {
        return Some(format!(
            "#{} is taken by {}",
            issue.number,
            issue.assignees.join(", ")
        ));
    }
    if matches!(issue.status.as_str(), "In progress" | "In review" | "Done") {
        return Some(format!("#{} is {}", issue.number, issue.status));
    }
    None
}

/// Why `make take` (or, with `experiment`, `make experiment`) is the wrong command for `issue`.
pub(crate) fn kind_refusal(issue: &Issue, experiment: bool) -> Option<String> {
    match (issue.kind == "Experiment", experiment) {
        (true, false) => Some(format!(
            "#{} is an Experiment: make experiment ISSUE={}",
            issue.number, issue.number
        )),
        (false, true) => Some(format!(
            "#{} is not an Experiment: make take ISSUE={}",
            issue.number, issue.number
        )),
        _ => None,
    }
}

/// The branch for issue `number`: `task/<number>-<a few words of the title>`.
pub(crate) fn branch(number: u64, title: &str) -> String {
    branch_in("task", number, title)
}

/// [`branch`] under another prefix (`exp` for an Experiment).
pub(crate) fn branch_in(prefix: &str, number: u64, title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() {
        format!("{prefix}/{number}")
    } else {
        format!("{prefix}/{number}-{}", words.join("-"))
    }
}

/// The ids `make take` needs, in one query.
pub(crate) const IDS: &str = "query($owner: String!, $name: String!, $number: Int!) {
  viewer { id login }
  repository(owner: $owner, name: $name) {
    planningStatuses(first: 20) { nodes { id name } }
    issue(number: $number) { id }
  }
}";

/// The mutations that assign issue `number` to the viewer and set it In progress.
pub(crate) fn mutations(ids: &Value) -> Result<Vec<(String, Value)>> {
    let issue = ids
        .pointer("/data/repository/issue/id")
        .and_then(Value::as_str)
        .ok_or("the issue was not found")?;
    let viewer = ids
        .pointer("/data/viewer/id")
        .and_then(Value::as_str)
        .ok_or("the account gh uses was not found")?;
    let status = ids
        .pointer("/data/repository/planningStatuses/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|s| s.get("name").and_then(Value::as_str) == Some("In progress"))
        .and_then(|s| s.get("id")?.as_str())
        .ok_or("the repository has no In progress status")?;
    Ok(vec![
        (
            "mutation($assignableId: ID!, $assigneeIds: [ID!]!) { addAssigneesToAssignable(input: {assignableId: $assignableId, assigneeIds: $assigneeIds}) { clientMutationId } }".to_owned(),
            json!({"assignableId": issue, "assigneeIds": [viewer]}),
        ),
        (
            "mutation($issueId: ID!, $statusId: ID!) { setIssueStatus(input: {issueId: $issueId, statusId: $statusId}) { clientMutationId } }".to_owned(),
            json!({"issueId": issue, "statusId": status}),
        ),
    ])
}

/// `make take N` with the tree and `graphql` given: returns the branch name.
pub(crate) fn take(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    issues: &[Issue],
    repository: (&str, &str),
    number: u64,
) -> Result<String> {
    take_as(graphql, issues, repository, number, false)
}

/// [`take`] for a Task or Bug, or with `experiment` for an Experiment (`make experiment`).
pub(crate) fn take_as(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    issues: &[Issue],
    (owner, name): (&str, &str),
    number: u64,
    experiment: bool,
) -> Result<String> {
    let command = if experiment { "experiment" } else { "take" };
    let issue = issues
        .iter()
        .find(|i| i.number == number)
        .ok_or(format!("#{number} is not an open issue"))?;
    if let Some(why) = kind_refusal(issue, experiment)
        .or_else(|| refusal(issue))
        .or_else(|| super::plan::hold::hold(issue, issues))
    {
        return Err(format!("make {command}: {why}; nothing was changed"));
    }
    let ids = graphql(
        IDS,
        &json!({"owner": owner, "name": name, "number": number}),
    )?;
    let calls = mutations(&ids)?;
    let (assign, status) = (&calls[0], &calls[1]);
    graphql(&assign.0, &assign.1)?;
    // Two sessions may assign at once: one that is not alone undoes its
    // assignment and refuses, before the status moves.
    let viewer = ids
        .pointer("/data/viewer/login")
        .and_then(Value::as_str)
        .unwrap_or("");
    let now = graphql(
        ASSIGNEES,
        &json!({"owner": owner, "name": name, "number": number}),
    )?;
    let others: Vec<&str> = now
        .pointer("/data/repository/issue/assignees/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| a.get("login")?.as_str())
        .filter(|login| *login != viewer)
        .collect();
    if !others.is_empty() {
        graphql(UNASSIGN, &assign.1)?;
        return Err(format!(
            "make {command}: #{number} was taken at the same moment by {}; your assignment was undone",
            others.join(", ")
        ));
    }
    graphql(&status.0, &status.1)?;
    Ok(branch_in(
        if experiment { "exp" } else { "task" },
        number,
        &issue.title,
    ))
}

/// Who holds issue `number` right after the assignment.
pub(crate) const ASSIGNEES: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) { issue(number: $number) { assignees(first: 10) { nodes { login } } } }
}";

/// Undoes the caller's assignment (same variables as the assignment).
pub(crate) const UNASSIGN: &str = "mutation($assignableId: ID!, $assigneeIds: [ID!]!) { removeAssigneesFromAssignable(input: {assignableId: $assignableId, assigneeIds: $assigneeIds}) { clientMutationId } }";

/// `make take N` (`TAKE` in the environment, from `make take N` or `ISSUE=N`).
pub(crate) fn command(root: &std::path::Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err("make take is the main session's: it assigns and moves issues".into());
    }
    let number = std::env::var("TAKE_ISSUE")
        .ok()
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("make take ISSUE=<number>")?;
    let issues = super::tree::load(root, true)?;
    let (owner, name) = super::repository(root)?;
    super::stale::command_guard(root, &issues, number, "take")?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let branch = take(&graphql, &issues, (&owner, &name), number)?;
    println!(
        "make take: #{number} is yours, In progress.\nbranch: {branch}\nthen focused tests and make ship; optional for a well-scoped Task given to a cheap model: {}",
        super::duel::hint(number)
    );
    Ok(())
}
