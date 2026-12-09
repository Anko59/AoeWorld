//! Planning on GitHub (docs/planning.md, #1544 step 3): the roadmap as a tree
//! of issues (goal, story, task, bug) with types, fields, statuses, sub-issues
//! and "blocked by" links. Every command reads the tree in one cached query
//! ([`tree`]); `make planning-setup` creates the types and fields it uses
//! ([`setup`]); `make next` ranks the ready work on it ([`next`]); `make
//! issue` places a new issue in the tree ([`link`]); `make take` starts one
//! ([`take`]); `make story` files a story under a goal ([`story`]); `make
//! roadmap-health` is the nightly gardener ([`health`]); `make plan` opens
//! the plan of a Story ([`plan`]); `make experiment` and `make report` run
//! Experiments ([`experiment`]).
pub(crate) mod duel;
pub(crate) mod experiment;
pub(crate) mod health;
pub(crate) mod link;
pub(crate) mod next;
pub(crate) mod plan;
pub(crate) mod roadmap;
pub(crate) mod setup;
pub(crate) mod ship_issue;
pub(crate) mod stale;
pub(crate) mod story;
pub(crate) mod take;
#[cfg(test)]
mod tests;
pub(crate) mod tree;

use serde_json::Value;
use std::path::Path;

/// One GraphQL request through `gh`, pinned to `origin`'s host whatever
/// `GH_HOST` or `GH_REPO` say, sent on standard input so arrays and numbers
/// keep their types. A response with `errors` is an error.
pub(crate) fn graphql(root: &Path, query: &str, variables: &Value) -> Result<Value, String> {
    use std::io::Write as _;
    let (host, _) = crate::ship::git::origin_host_repository(root).map_err(|e| e.to_string())?;
    let request = serde_json::json!({"query": query, "variables": variables}).to_string();
    let mut child = crate::ship::gh_command()?
        .current_dir(root)
        .args(["api", "--hostname", &host, "graphql", "--input", "-"])
        .env_remove("GH_HOST")
        .env_remove("GH_REPO")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(request.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "gh api graphql: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let answer: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    match answer.get("errors") {
        Some(errors) => Err(format!("GraphQL: {errors}")),
        None => Ok(answer),
    }
}

/// The owner and the name of `origin`'s repository.
pub(crate) fn repository(root: &Path) -> Result<(String, String), String> {
    let repository = crate::ship::git::origin_repository(root).map_err(|e| e.to_string())?;
    let (owner, name) = repository
        .split_once('/')
        .ok_or("origin names no owner/repository")?;
    Ok((owner.to_owned(), name.to_owned()))
}

/// `make planning-setup`: the types and fields on the owner's account;
/// `PLANNING_APPLY=1` creates what is missing (the owner's decision).
pub(crate) fn setup_command(root: &Path) -> Result<(), String> {
    let (owner, name) = repository(root)?;
    let apply = std::env::var("PLANNING_APPLY").as_deref() == Ok("1");
    let graphql = |query: &str, variables: &Value| graphql(root, query, variables);
    setup::run(&graphql, &owner, &name, apply)
}
