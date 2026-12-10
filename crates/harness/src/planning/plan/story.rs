//! One Story read for a plan: its fields and body, in one query.
use crate::planning::tree::{self, Issue};
use serde_json::{Value, json};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The Story and what a plan needs of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Story {
    pub(crate) issue: Issue,
    pub(crate) body: String,
    pub(crate) open: bool,
    /// The parent Goal: its number and title.
    pub(crate) goal: Option<(u64, String)>,
}

pub(crate) const QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    issue(number: $number) {
      number title body url state createdAt
      issueType { name }
      parent { number title }
      status { name }
      labels(first: 20) { nodes { name } }
      issueFieldValues(first: 10) { nodes {
        __typename
        ... on IssueFieldSingleSelectValue { name field { ... on IssueFieldSingleSelect { name } } }
        ... on IssueFieldTextValue { value field { ... on IssueFieldText { name } } }
      } }
    }
  }
}";

/// Reads issue `number`.
pub(crate) fn read(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    (owner, name): (&str, &str),
    number: u64,
) -> Result<Story> {
    let answer = graphql(
        QUERY,
        &json!({"owner": owner, "name": name, "number": number}),
    )?;
    let node = answer
        .pointer("/data/repository/issue")
        .filter(|n| !n.is_null())
        .ok_or(format!("#{number} was not found"))?;
    let text = |pointer: &str| {
        node.pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    Ok(Story {
        issue: tree::issue(node),
        body: text("/body"),
        open: text("/state") == "OPEN",
        goal: node
            .pointer("/parent/number")
            .and_then(Value::as_u64)
            .map(|n| (n, text("/parent/title"))),
    })
}

impl Story {
    /// Why this issue cannot have a plan, if it cannot.
    pub(crate) fn refusal(&self) -> Option<String> {
        let number = self.issue.number;
        if !matches!(self.issue.kind.as_str(), "Story" | "Experiment") {
            let kind = if self.issue.kind.is_empty() {
                "an issue with no type"
            } else {
                &self.issue.kind
            };
            return Some(format!("#{number} is {kind}, not a Story or an Experiment"));
        }
        (!self.open).then(|| format!("#{number} is closed"))
    }
}
