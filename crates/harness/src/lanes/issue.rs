//! What the small-fix and follow-up lanes read about the issue a change closes
//! (docs/lanes.md#issue-lanes): its type and its Source field, in one query,
//! and the lines the change adds. The facts come from GitHub, never from the
//! agent's word; without an issue, or when GitHub cannot answer, the change
//! keeps the lane its paths give.
use serde_json::{Value, json};
use std::path::Path;

/// The facts of the issue a change closes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    /// `Bug`, `Task`, `Story`, … or empty when the issue has no type.
    pub(crate) kind: String,
    /// The Source field (`review-finding`, `playtest`, …) or empty.
    pub(crate) source: String,
    /// Sub-issues: all, and the closed ones.
    pub(crate) children: (u64, u64),
    /// The body holds an unticked box: planned work that is not done.
    pub(crate) open_boxes: bool,
    /// Whether the issue is open.
    pub(crate) open: bool,
}

const QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    issue(number: $number) {
      state body
      issueType { name }
      subIssuesSummary { total completed }
      issueFieldValues(first: 10) { nodes {
        __typename
        ... on IssueFieldSingleSelectValue { name field { ... on IssueFieldSingleSelect { name } } }
        ... on IssueFieldTextValue { value field { ... on IssueFieldText { name } } }
      } }
    }
  }
}";

/// The facts in an answer to [`QUERY`].
pub(crate) fn parse(answer: &Value) -> Option<Facts> {
    let issue = answer
        .pointer("/data/repository/issue")
        .filter(|i| !i.is_null())?;
    let read = crate::planning::tree::issue(issue);
    Some(Facts {
        kind: read.kind,
        source: read.fields.get("Source").cloned().unwrap_or_default(),
        children: read.children,
        open_boxes: read.open_boxes,
        open: issue.get("state").and_then(Value::as_str) != Some("CLOSED"),
    })
}

/// The facts of issue `number`, through `graphql`.
pub(crate) fn read(
    graphql: &dyn Fn(&str, &Value) -> Result<Value, String>,
    (owner, name): (&str, &str),
    number: u64,
) -> Result<Facts, String> {
    let answer = graphql(
        QUERY,
        &json!({"owner": owner, "name": name, "number": number}),
    )?;
    parse(&answer).ok_or(format!("issue #{number} was not found"))
}

/// The facts of the issue `make ship` closes, from GitHub.
pub(crate) fn of_issue(root: &Path, number: u64) -> Result<Facts, String> {
    let (owner, name) = crate::planning::repository(root)?;
    let graphql = |query: &str, variables: &Value| crate::planning::graphql(root, query, variables);
    read(&graphql, (&owner, &name), number)
}

/// The lines a change adds, as the pull request levels count them
/// (`gates/levels.json`): a binary file counts as the levels' binary size.
pub(crate) fn added_lines(root: &Path, merge_base: &str, head: &str) -> Result<u64, String> {
    let numstat = crate::ship::git::git_raw(
        root,
        &["diff", "--numstat", "--no-renames", merge_base, head, "--"],
    )
    .map_err(|e| e.to_string())?;
    Ok(count(&numstat))
}

/// The added lines in `git diff --numstat` output; a binary file counts as
/// the levels' size of one (61), which is above every small-fix limit.
pub(crate) fn count(numstat: &str) -> u64 {
    numstat
        .lines()
        .map(|line| {
            line.split('\t')
                .next()
                .and_then(|added| added.parse::<u64>().ok())
                .unwrap_or(61)
        })
        .sum()
}
