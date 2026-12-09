//! `make planning-setup` (docs/planning.md#setup): the issue types and fields
//! the planning tree uses, created on the repository owner's account when
//! missing. It reads what exists in one query and creates only what is absent;
//! it never renames, edits or deletes a type, a field or an option. Without
//! `PLANNING_APPLY=1` it only prints what it would create.
use serde_json::{Value, json};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// GraphQL mutations with their variables, and the lines to print.
pub(crate) type Plan = (Vec<(String, Value)>, Vec<String>);

/// An issue type the tree needs: name, colour, description.
pub(crate) const TYPES: [(&str, &str, &str); 5] = [
    (
        "Goal",
        "PURPLE",
        "A direction the owner sets, with its success measure",
    ),
    (
        "Story",
        "GREEN",
        "An outcome the owner will notice, or a problem he raised",
    ),
    ("Task", "YELLOW", "One pull request"),
    ("Bug", "RED", "A defect with a way to reproduce it"),
    (
        "Experiment",
        "BLUE",
        "A timeboxed question answered by code that may never merge; ends in a report and a decision",
    ),
];

/// A field: name, description, and its options (none: a text field).
pub(crate) const FIELDS: [(&str, &str, &[&str]); 5] = [
    (
        "Priority",
        "The owner's emphasis; only the owner or the orchestrator sets it",
        &["P0", "P1", "P2", "P3"],
    ),
    (
        "Area",
        "The part of the game or of the work system",
        &[
            "simulation",
            "movement",
            "combat",
            "economy",
            "hierarchy",
            "ai",
            "interface",
            "rendering",
            "map",
            "scale",
            "harness",
            "ci",
        ],
    ),
    (
        "Size",
        "Decides whether a story needs a plan (M and L do)",
        &["S", "M", "L"],
    ),
    (
        "Source",
        "Where the work comes from",
        &[
            "playtest",
            "owner-ask",
            "agent",
            "review-finding",
            "nightly",
        ],
    ),
    (
        "Metric",
        "The row of gates/benchmark/rows.json or the playtest check that says it worked",
        &[],
    ),
];

/// What exists, in one query.
pub(crate) const READ: &str = "query($owner: String!, $name: String!) {
  repositoryOwner(login: $owner) { id }
  repository(owner: $owner, name: $name) {
    issueTypes(first: 25) { nodes { name } }
    issueFields(first: 25) { nodes {
      ... on IssueFieldSingleSelect { name options { name } }
      ... on IssueFieldText { name }
    } }
  }
}";

/// What the setup would create, as GraphQL mutations with their variables,
/// and the lines it prints. A single-select field that exists keeps its
/// options; a missing option is only reported.
pub(crate) fn plan(existing: &Value) -> Result<Plan> {
    let owner = existing
        .pointer("/data/repositoryOwner/id")
        .and_then(Value::as_str)
        .ok_or("the owner of the repository was not found")?;
    let list = |pointer: &str| -> Vec<Value> {
        existing
            .pointer(pointer)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let types: Vec<String> = list("/data/repository/issueTypes/nodes")
        .iter()
        .filter_map(|t| t.get("name")?.as_str().map(str::to_owned))
        .collect();
    let fields = list("/data/repository/issueFields/nodes");
    let mut calls = Vec::new();
    let mut said = Vec::new();
    for (name, color, description) in TYPES {
        if types.iter().any(|t| t == name) {
            said.push(format!("type {name}: exists"));
            continue;
        }
        said.push(format!("type {name}: create ({color})"));
        calls.push((
            "mutation($ownerId: ID!, $name: String!, $description: String, $color: IssueTypeColor) { createIssueType(input: {ownerId: $ownerId, name: $name, description: $description, color: $color, isEnabled: true}) { issueType { name } } }".to_owned(),
            json!({"ownerId": owner, "name": name, "description": description, "color": color}),
        ));
    }
    for (name, description, options) in FIELDS {
        let found = fields
            .iter()
            .find(|f| f.get("name").and_then(Value::as_str) == Some(name));
        if let Some(found) = found {
            let have: Vec<&str> = found
                .get("options")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|o| o.get("name")?.as_str())
                .collect();
            let missing: Vec<&str> = options
                .iter()
                .copied()
                .filter(|o| !have.contains(o))
                .collect();
            said.push(if missing.is_empty() {
                format!("field {name}: exists")
            } else {
                format!(
                    "field {name}: exists; options missing, add them by hand: {}",
                    missing.join(", ")
                )
            });
            continue;
        }
        let data_type = if options.is_empty() {
            "TEXT"
        } else {
            "SINGLE_SELECT"
        };
        said.push(format!(
            "field {name}: create ({data_type}{})",
            if options.is_empty() {
                String::new()
            } else {
                format!(": {}", options.join(", "))
            }
        ));
        let options: Vec<Value> = options
            .iter()
            .enumerate()
            .map(|(i, o)| json!({"name": o, "color": "GRAY", "priority": i + 1}))
            .collect();
        calls.push((
            "mutation($ownerId: ID!, $name: String!, $description: String, $dataType: IssueFieldDataType!, $options: [IssueFieldSingleSelectOptionInput!]) { createIssueField(input: {ownerId: $ownerId, name: $name, description: $description, dataType: $dataType, options: $options, visibility: ALL}) { issueField { ... on IssueFieldText { name } ... on IssueFieldSingleSelect { name } } } }".to_owned(),
            json!({"ownerId": owner, "name": name, "description": description, "dataType": data_type, "options": if options.is_empty() { Value::Null } else { Value::Array(options) }}),
        ));
    }
    Ok((calls, said))
}

/// `make planning-setup`: prints the plan; with `apply`, runs it.
pub(crate) fn run(
    graphql: &dyn Fn(&str, &Value) -> Result<Value>,
    owner: &str,
    name: &str,
    apply: bool,
) -> Result<()> {
    let existing = graphql(READ, &json!({"owner": owner, "name": name}))?;
    let (calls, said) = plan(&existing)?;
    for line in &said {
        println!("planning-setup: {line}");
    }
    if calls.is_empty() {
        println!("planning-setup: nothing to create");
        return Ok(());
    }
    if !apply {
        println!(
            "planning-setup: {} to create; run again with PLANNING_APPLY=1 to create them",
            calls.len()
        );
        return Ok(());
    }
    for (mutation, variables) in &calls {
        graphql(mutation, variables)?;
    }
    println!("planning-setup: created {}", calls.len());
    Ok(())
}
