//! The planning tree (docs/planning.md): every open issue with its type,
//! parent, status, blockers, labels and field values, read in one paged
//! GraphQL query (100 issues a call, one point of quota each) and cached for a
//! few minutes, so no command walks the tree issue by issue.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The query; `$after` pages through the open issues, oldest first.
pub(crate) const QUERY: &str = "query($owner: String!, $name: String!, $after: String) {
  repository(owner: $owner, name: $name) {
    issues(states: OPEN, first: 100, after: $after, orderBy: {field: CREATED_AT, direction: ASC}) {
      pageInfo { hasNextPage endCursor }
      nodes {
        number title url createdAt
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
pub(crate) struct Issue {
    pub(crate) number: u64,
    pub(crate) title: String,
    pub(crate) url: String,
    pub(crate) created: String,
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
    Issue {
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
) -> Result<Vec<Issue>> {
    let mut issues = Vec::new();
    let mut after = Value::Null;
    for _ in 0..PAGES {
        let answer = graphql(&json!({"owner": owner, "name": name, "after": after}))?;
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
    let issues = read(&graphql, owner, name)?;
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
