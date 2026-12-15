//! Placing an issue in the planning tree (docs/planning.md#filing): `make
//! issue` takes two more optional header lines, `type: Task|Bug|Story|Goal|Experiment`
//! and `parent: #N`, and after the issue is opened sets its type and makes it
//! a sub-issue of N, with one query for the ids and one mutation each.
use serde_json::{Value, json};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The planning lines of an issue's header.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Placement {
    pub(crate) kind: Option<String>,
    pub(crate) parent: Option<u64>,
    /// Field name (`Area`, `Source`, `Priority`) and the option's name.
    pub(crate) fields: Vec<(String, String)>,
    /// The status a new issue starts in (`Backlog`, `Todo`).
    pub(crate) status: Option<String>,
}

impl Placement {
    pub(crate) fn is_empty(&self) -> bool {
        self.kind.is_none()
            && self.parent.is_none()
            && self.fields.is_empty()
            && self.status.is_none()
    }
}

/// The header lines that set a field: line prefix and field name.
const FIELD_LINES: [(&str, &str); 3] = [
    ("area: ", "Area"),
    ("source: ", "Source"),
    ("priority: ", "Priority"),
];

/// The types an agent may give an issue.
pub(crate) const KINDS: [&str; 5] = ["Goal", "Story", "Task", "Bug", "Experiment"];

/// Takes the `type:` and `parent:` lines out of the header of a `make issue`
/// document (before its blank line) and returns the rest unchanged.
pub(crate) fn split(input: &str) -> Result<(String, Placement)> {
    let Some((header, body)) = input.split_once("\n\n") else {
        return Ok((input.to_owned(), Placement::default()));
    };
    let mut placement = Placement::default();
    let mut kept = Vec::new();
    for (index, line) in header.lines().enumerate() {
        if index > 0
            && let Some(kind) = line.strip_prefix("type: ")
        {
            let kind = kind.trim();
            if !KINDS.contains(&kind) {
                return Err(format!("type: {kind} is not one of {}", KINDS.join(", ")));
            }
            if placement.kind.replace(kind.to_owned()).is_some() {
                return Err("the header has two type lines".into());
            }
        } else if index > 0
            && let Some(parent) = line.strip_prefix("parent: ")
        {
            let number = parent
                .trim()
                .trim_start_matches('#')
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or(format!("parent: {parent} is not an issue number"))?;
            if placement.parent.replace(number).is_some() {
                return Err("the header has two parent lines".into());
            }
        } else if index > 0
            && let Some((prefix, field)) = FIELD_LINES.iter().find(|(p, _)| line.starts_with(p))
        {
            let value = line[prefix.len()..].trim();
            // A Source of review-finding or nightly is what the harness and the
            // owner's sessions set on GitHub, never an agent's own word: it
            // picks the follow-up lane.
            if *field == "Source" && ["review-finding", "nightly"].contains(&value) {
                return Err(format!(
                    "source: {value} is set on GitHub by the owner's session, not by the document"
                ));
            }
            if value.is_empty() || placement.fields.iter().any(|(f, _)| f == field) {
                return Err(format!("the header has an empty or repeated {field} line"));
            }
            placement
                .fields
                .push(((*field).to_owned(), value.to_owned()));
        } else if index > 0
            && let Some(status) = line.strip_prefix("status: ")
        {
            let status = status.trim();
            if !["Backlog", "Todo"].contains(&status) || placement.status.is_some() {
                return Err(format!(
                    "status: {status} is not Backlog or Todo, or repeated"
                ));
            }
            placement.status = Some(status.to_owned());
        } else {
            kept.push(line);
        }
    }
    Ok((format!("{}\n\n{body}", kept.join("\n")), placement))
}

/// The field and status ids, and the types, every placement query reads.
macro_rules! lookups {
    () => {
        "issueTypes(first: 25) { nodes { id name } }
    issueFields(first: 25) { nodes {
      ... on IssueFieldSingleSelect { id name options { id name } }
      ... on IssueFieldText { id name }
    } }
    planningStatuses(first: 20) { nodes { id name } }"
    };
}

/// The ids the mutations need, in one query.
pub(crate) const IDS: &str = concat!(
    "query($owner: String!, $name: String!, $number: Int!, $parent: Int!) {
  repository(owner: $owner, name: $name) {
    ",
    lookups!(),
    "
    issue(number: $number) {
      id status { name } issueType { name } parent { number }
      issueFieldValues(first: 100) { nodes {
        ... on IssueFieldSingleSelectValue { name field { ... on IssueFieldSingleSelect { name } } }
      } }
    }
    parent: issue(number: $parent) { id issueType { name } }
  }
}"
);

/// The mutations that place issue `number` as `placement` says, from the
/// answer to [`IDS`], under the rules of [`allowed_under`].
pub(crate) fn mutations(ids: &Value, placement: &Placement) -> Result<Vec<(String, Value)>> {
    let issue = ids
        .pointer("/data/repository/issue/id")
        .and_then(Value::as_str)
        .ok_or("the new issue was not found")?;
    let current = &ids["data"]["repository"]["issue"];
    let mut calls = Vec::new();
    if let Some(kind) = &placement.kind
        && current.pointer("/issueType/name").and_then(Value::as_str) != Some(kind)
    {
        let type_id = ids
            .pointer("/data/repository/issueTypes/nodes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|t| t.get("name").and_then(Value::as_str) == Some(kind))
            .and_then(|t| t.get("id")?.as_str())
            .ok_or(format!(
                "the repository has no issue type {kind}: run make planning-setup"
            ))?;
        calls.push((
            "mutation($issueId: ID!, $issueTypeId: ID!) { updateIssueIssueType(input: {issueId: $issueId, issueTypeId: $issueTypeId}) { issue { number } } }".to_owned(),
            json!({"issueId": issue, "issueTypeId": type_id}),
        ));
    }
    let mut fields = placement.fields.clone();
    if let Some(values) = current
        .pointer("/issueFieldValues/nodes")
        .and_then(Value::as_array)
    {
        fields.retain(|(field, option)| {
            !values
                .iter()
                .any(|v| v["field"]["name"] == *field && v["name"] == *option)
        });
    }
    let inputs = field_inputs(ids, &fields)?;
    if !inputs.is_empty() {
        calls.push((
            "mutation($issueId: ID!, $issueFields: [IssueFieldCreateOrUpdateInput!]!) { setIssueFieldValue(input: {issueId: $issueId, issueFields: $issueFields}) { clientMutationId } }".to_owned(),
            json!({"issueId": issue, "issueFields": inputs}),
        ));
    }
    if let Some(status) = &placement.status {
        let current = ids
            .pointer("/data/repository/issue/status/name")
            .and_then(Value::as_str)
            .unwrap_or("");
        // A status the issue already has is the board's, not this document's.
        if current.is_empty() {
            calls.push((
                "mutation($issueId: ID!, $statusId: ID!) { setIssueStatus(input: {issueId: $issueId, statusId: $statusId}) { clientMutationId } }".to_owned(),
                json!({"issueId": issue, "statusId": status_id(ids, status)?}),
            ));
        }
    }
    if placement.parent.is_some()
        && current.pointer("/parent/number").and_then(Value::as_u64) != placement.parent
    {
        let parent = ids
            .pointer("/data/repository/parent")
            .filter(|p| !p.is_null())
            .ok_or("the parent issue was not found")?;
        let parent_kind = parent
            .pointer("/issueType/name")
            .and_then(Value::as_str)
            .unwrap_or("");
        allowed_under(placement.kind.as_deref(), parent_kind)?;
        let parent_id = parent
            .get("id")
            .and_then(Value::as_str)
            .ok_or("the parent has no id")?;
        calls.push((
            "mutation($issueId: ID!, $subIssueId: ID!) { addSubIssue(input: {issueId: $issueId, subIssueId: $subIssueId, replaceParent: true}) { issue { number } } }".to_owned(),
            json!({"issueId": parent_id, "subIssueId": issue}),
        ));
    }
    Ok(calls)
}

/// The ids of the fields and options a placement sets, from the answer to
/// [`IDS`] or [`CHECK`]; an unknown field or option is an error.
pub(crate) fn field_inputs(ids: &Value, fields: &[(String, String)]) -> Result<Vec<Value>> {
    let nodes = ids
        .pointer("/data/repository/issueFields/nodes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut inputs = Vec::new();
    for (name, value) in fields {
        let field = nodes
            .iter()
            .find(|f| f.get("name").and_then(Value::as_str) == Some(name))
            .ok_or(format!(
                "the repository has no field {name}: run make planning-setup"
            ))?;
        let field_id = field.get("id").cloned().unwrap_or(Value::Null);
        let Some(options) = field.get("options").and_then(Value::as_array) else {
            inputs.push(json!({"fieldId": field_id, "textValue": value}));
            continue;
        };
        let option = options
            .iter()
            .find(|o| o.get("name").and_then(Value::as_str) == Some(value))
            .and_then(|o| o.get("id"))
            .ok_or_else(|| {
                let names: Vec<&str> = options
                    .iter()
                    .filter_map(|o| o.get("name")?.as_str())
                    .collect();
                format!("{name}: {value} is not one of {}", names.join(", "))
            })?;
        inputs.push(json!({"fieldId": field_id, "singleSelectOptionId": option}));
    }
    Ok(inputs)
}

/// The id of the status called `name`.
pub(crate) fn status_id(ids: &Value, name: &str) -> Result<Value> {
    ids.pointer("/data/repository/planningStatuses/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|s| s.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|s| s.get("id").cloned())
        .ok_or(format!("the repository has no status {name}"))
}

/// A Task, Bug or Experiment (or an issue with no type) may hang under a Story
/// or Goal, a Story only under a Goal, a Goal under nothing: the tree keeps its shape.
pub(crate) fn allowed_under(kind: Option<&str>, parent_kind: &str) -> Result<()> {
    let allowed: &[&str] = match kind {
        Some("Goal") => &[],
        Some("Story") => &["Goal"],
        _ => &["Goal", "Story"],
    };
    if allowed.contains(&parent_kind) {
        return Ok(());
    }
    Err(format!(
        "a {} cannot hang under a {}",
        kind.unwrap_or("issue"),
        if parent_kind.is_empty() {
            "issue with no type"
        } else {
            parent_kind
        }
    ))
}

/// What is checked before the issue is opened, in one query: the types, and
/// the parent when there is one (no stand-in number is ever looked up).
pub(crate) const CHECK: &str = concat!(
    "query($owner: String!, $name: String!, $parent: Int!) {
  repository(owner: $owner, name: $name) {
    ",
    lookups!(),
    "
    parent: issue(number: $parent) { issueType { name } }
  }
}"
);
pub(crate) const CHECK_TYPES: &str = concat!(
    "query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    ",
    lookups!(),
    "
  }
}"
);

/// Refuses a placement before anything is opened: an unknown type, a parent
/// that does not exist, or one the tree's shape forbids.
pub(crate) fn precheck(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    (owner, name): (&str, &str),
    placement: &Placement,
) -> Result<()> {
    if placement.is_empty() {
        return Ok(());
    }
    let found = match placement.parent {
        Some(parent) => graphql(
            CHECK,
            &json!({"owner": owner, "name": name, "parent": parent}),
        )?,
        None => graphql(CHECK_TYPES, &json!({"owner": owner, "name": name}))?,
    };
    if let Some(kind) = &placement.kind {
        let known = found
            .pointer("/data/repository/issueTypes/nodes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|t| t.get("name").and_then(Value::as_str) == Some(kind));
        if !known {
            return Err(format!(
                "the repository has no issue type {kind}: run make planning-setup"
            ));
        }
    }
    field_inputs(&found, &placement.fields)?;
    if let Some(status) = &placement.status {
        status_id(&found, status)?;
    }
    if placement.parent.is_some() {
        let parent = found
            .pointer("/data/repository/parent")
            .filter(|p| !p.is_null())
            .ok_or("the parent issue was not found")?;
        allowed_under(
            placement.kind.as_deref(),
            parent
                .pointer("/issueType/name")
                .and_then(Value::as_str)
                .unwrap_or(""),
        )?;
    }
    Ok(())
}

/// The number at the end of an issue URL `gh issue create` prints.
pub(crate) fn number_of(url: &str) -> Option<u64> {
    url.trim().rsplit('/').next()?.parse().ok()
}

/// Places issue `number` in the tree ([`precheck`] ran before it was opened).
pub(crate) fn place(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    (owner, name): (&str, &str),
    number: u64,
    placement: &Placement,
) -> Result<()> {
    if placement.is_empty() {
        return Ok(());
    }
    let ids = graphql(
        IDS,
        &json!({"owner": owner, "name": name, "number": number, "parent": placement.parent.unwrap_or(number)}),
    )?;
    for (mutation, variables) in mutations(&ids, placement)? {
        graphql(&mutation, &variables)?;
    }
    Ok(())
}
