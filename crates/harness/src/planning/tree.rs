//! The planning tree (docs/planning.md): every open issue with its type,
//! parent, status, blockers, labels and field values, read in one paged
//! GraphQL query (100 issues a call, one point of quota each) and cached for a
//! few minutes, so no command walks the tree issue by issue.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The query; `$after` pages through the open issues, oldest first. `$health`
/// adds what the nightly gardener reads (bodies, branch and pull request
/// activity); it stays off for every other command.
pub(crate) const QUERY: &str = "query($owner: String!, $name: String!, $after: String, $health: Boolean = false) {
  repository(owner: $owner, name: $name) {
    issues(states: OPEN, first: 100, after: $after, orderBy: {field: CREATED_AT, direction: ASC}) {
      pageInfo { hasNextPage endCursor }
      nodes {
        id number title url createdAt updatedAt
        body @include(if: $health)
        linkedBranches(first: 3) @include(if: $health) { nodes { ref { target { ... on Commit { committedDate } } } } }
        closedByPullRequestsReferences(first: 3, includeClosedPrs: true) @include(if: $health) { nodes { updatedAt } }
        assigned: timelineItems(last: 3, itemTypes: [ASSIGNED_EVENT]) @include(if: $health) { nodes { ... on AssignedEvent { createdAt } } }
        issueType { name }
        parent { number }
        status { name }
        assignees(first: 5) { nodes { login } }
        labels(first: 20) { nodes { name } }
        blockedBy(first: 20) { nodes { number state } }
        subIssuesSummary { total completed }
        issueFieldValues(first: 10) { nodes {
          __typename
          ... on IssueFieldSingleSelectValue { name field { ... on IssueFieldSingleSelect { name } } }
          ... on IssueFieldTextValue { value field { ... on IssueFieldText { name } } }
        } }
      }
    }
  }
}";

/// The most pages one read takes: 1,000 open issues.
const PAGES: usize = 10;
/// How long a cached tree answers (seconds).
pub(crate) const FRESH: u64 = 600;
const CACHE: &str = ".cache/planning/tree.json";

/// One open issue as the planning commands see it.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Issue {
    /// The GraphQL node id, for mutations.
    pub(crate) id: String,
    pub(crate) number: u64,
    pub(crate) title: String,
    pub(crate) url: String,
    pub(crate) created: String,
    /// When GitHub last changed the issue.
    pub(crate) updated: String,
    /// The latest of `updated` and the commits and pull requests linked to it
    /// (read only for the gardener).
    pub(crate) activity: String,
    /// The body says a branch merged and the ask needs a check (gardener only).
    pub(crate) merged_check: bool,
    /// When the issue was last assigned (gardener only).
    pub(crate) taken_at: String,
    /// The hours of an Experiment's `## Timebox` (gardener only).
    pub(crate) timebox_hours: Option<u64>,
    /// The experiment a body names as its `Source: experiment #N` (gardener only).
    pub(crate) from_experiment: Option<u64>,
    /// `Goal`, `Story`, `Task`, `Bug`, … or empty when the issue has no type.
    pub(crate) kind: String,
    pub(crate) parent: Option<u64>,
    pub(crate) status: String,
    pub(crate) assignees: Vec<String>,
    pub(crate) labels: Vec<String>,
    /// Open issues this one waits on.
    pub(crate) blocked_by: Vec<u64>,
    pub(crate) children: (u64, u64),
    /// Field name to value (`Priority` to `P1`, `Size` to `M`).
    pub(crate) fields: BTreeMap<String, String>,
}

fn text(value: &Value, pointer: &str) -> String {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn names(value: &Value, pointer: &str, field: &str) -> Vec<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|n| n.get(field)?.as_str().map(str::to_owned))
        .collect()
}

/// Whether a body carries the note `merged in #N: check …` that the owner's
/// migration of the roadmap wrote into stories whose branch had merged, and
/// that a session may write by hand.
pub(crate) fn merged_note(body: &str) -> bool {
    body.match_indices("merged in #").any(|(at, found)| {
        let rest = &body[at + found.len()..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        digits > 0 && rest[digits..].starts_with(": check")
    })
}

/// One issue node of the query.
pub(crate) fn issue(node: &Value) -> Issue {
    let fields = node
        .pointer("/issueFieldValues/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let name = v.pointer("/field/name")?.as_str()?.to_owned();
            let value = v
                .get("name")
                .or_else(|| v.get("value"))?
                .as_str()?
                .to_owned();
            Some((name, value))
        })
        .collect();
    let blocked_by = node
        .pointer("/blockedBy/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|b| b.get("state").and_then(Value::as_str) == Some("OPEN"))
        .filter_map(|b| b.get("number")?.as_u64())
        .collect();
    let updated = text(node, "/updatedAt");
    let dates = |pointer: &str, field: &str| -> Vec<String> {
        node.pointer(pointer)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|n| n.pointer(field)?.as_str().map(str::to_owned))
            .collect()
    };
    // ISO timestamps sort as text.
    let activity = dates("/linkedBranches/nodes", "/ref/target/committedDate")
        .into_iter()
        .chain(dates("/closedByPullRequestsReferences/nodes", "/updatedAt"))
        .chain([updated.clone()])
        .max()
        .unwrap_or_default();
    let body = text(node, "/body");
    Issue {
        id: text(node, "/id"),
        taken_at: dates("/assigned/nodes", "/createdAt")
            .into_iter()
            .max()
            .unwrap_or_default(),
        timebox_hours: super::experiment::timebox_hours(&body),
        from_experiment: super::experiment::source_of(&body),
        updated,
        activity,
        merged_check: merged_note(&body),
        number: node.get("number").and_then(Value::as_u64).unwrap_or(0),
        title: text(node, "/title"),
        url: text(node, "/url"),
        created: text(node, "/createdAt"),
        kind: text(node, "/issueType/name"),
        parent: node.pointer("/parent/number").and_then(Value::as_u64),
        status: text(node, "/status/name"),
        assignees: names(node, "/assignees/nodes", "login"),
        labels: names(node, "/labels/nodes", "name"),
        blocked_by,
        children: (
            node.pointer("/subIssuesSummary/total")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            node.pointer("/subIssuesSummary/completed")
                .and_then(Value::as_u64)
                .unwrap_or(0),
        ),
        fields,
    }
}

/// Every open issue, through `graphql` (variables in, response out).
pub(crate) fn read(
    graphql: &dyn Fn(&Value) -> Result<Value>,
    owner: &str,
    name: &str,
    health: bool,
) -> Result<Vec<Issue>> {
    let mut issues = Vec::new();
    let mut after = Value::Null;
    for _ in 0..PAGES {
        let answer =
            graphql(&json!({"owner": owner, "name": name, "after": after, "health": health}))?;
        let page = answer
            .pointer("/data/repository/issues")
            .ok_or_else(|| format!("the planning query answered no issues: {answer}"))?;
        issues.extend(
            page.get("nodes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(issue),
        );
        if page.pointer("/pageInfo/hasNextPage") != Some(&Value::Bool(true)) {
            return Ok(issues);
        }
        after = page
            .pointer("/pageInfo/endCursor")
            .cloned()
            .unwrap_or(Value::Null);
    }
    Err(format!(
        "more than {} open issues: the planning tree stops reading there",
        PAGES * 100
    ))
}

#[derive(Deserialize, Serialize)]
struct Cached {
    read_at: u64,
    issues: Vec<Issue>,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The tree from the cache when it is younger than [`FRESH`] seconds and
/// `fresh` is not asked, else from GitHub (then cached).
pub(crate) fn load(root: &Path, fresh: bool) -> Result<Vec<Issue>> {
    let cache = root.join(CACHE);
    if !fresh
        && let Some(cached) = fs::read(&cache)
            .ok()
            .and_then(|b| serde_json::from_slice::<Cached>(&b).ok())
        && now().saturating_sub(cached.read_at) < FRESH
    {
        return Ok(cached.issues);
    }
    // Pinned to origin's host, whatever GH_HOST or GH_REPO say, as every
    // issue command is (`ship/issues.rs`).
    let (host, repository) =
        crate::ship::git::origin_host_repository(root).map_err(|e| e.to_string())?;
    let (owner, name) = repository
        .split_once('/')
        .ok_or("origin names no owner/repository")?;
    let graphql = |variables: &Value| -> Result<Value> {
        let mut args = vec![
            "api".to_owned(),
            "--hostname".to_owned(),
            host.clone(),
            "graphql".to_owned(),
            "-f".to_owned(),
            format!("query={QUERY}"),
        ];
        for (key, value) in variables.as_object().into_iter().flatten() {
            if let Some(text) = value.as_str() {
                args.extend(["-f".to_owned(), format!("{key}={text}")]);
            } else if let Some(flag) = value.as_bool() {
                args.extend(["-F".to_owned(), format!("{key}={flag}")]);
            }
        }
        let output = crate::ship::gh_command()?
            .current_dir(root)
            .args(&args)
            .env_remove("GH_HOST")
            .env_remove("GH_REPO")
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "gh api graphql: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
    };
    let mut issues = read(&graphql, owner, name, false)?;
    // A Story's `plan-passed` counts only for the plan its verdict reviewed.
    let plan_graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    super::plan::hold::verify(&mut issues, &plan_graphql, (owner, name))?;
    if let Some(parent) = cache.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(
        &cache,
        serde_json::to_vec(&Cached {
            read_at: now(),
            issues: issues.clone(),
        })
        .unwrap_or_default(),
    );
    Ok(issues)
}

/// The tree for the nightly gardener (docs/planning.md#health): always from
/// GitHub, with bodies and branch and pull request activity, never cached.
pub(crate) fn load_health(root: &Path) -> Result<Vec<Issue>> {
    let (owner, name) = super::repository(root)?;
    let graphql = |variables: &Value| super::graphql(root, QUERY, variables);
    read(&graphql, &owner, &name, true)
}
