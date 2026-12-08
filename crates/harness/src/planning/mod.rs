//! Planning on GitHub (docs/planning.md, #1544 step 3): the roadmap as a tree
//! of issues (goal, story, task, bug) with types, fields, statuses, sub-issues
//! and "blocked by" links. Every command reads the tree in one cached query
//! ([`tree`]); `make planning-setup` creates the types and fields it uses
//! ([`setup`]); `make next` ranks the ready work on it ([`next`]).
pub(crate) mod next;
pub(crate) mod setup;
#[cfg(test)]
mod tests;
pub(crate) mod tree;

use std::path::Path;

/// `make planning-setup`: the types and fields on the owner's account;
/// `PLANNING_APPLY=1` creates what is missing (the owner's decision).
pub(crate) fn setup_command(root: &Path) -> Result<(), String> {
    let repository = crate::ship::git::origin_repository(root).map_err(|e| e.to_string())?;
    let (owner, name) = repository
        .split_once('/')
        .ok_or("origin names no owner/repository")?;
    let apply = std::env::var("PLANNING_APPLY").as_deref() == Ok("1");
    let graphql =
        |query: &str, variables: &serde_json::Value| -> Result<serde_json::Value, String> {
            // One JSON request on standard input: options and arrays keep their types.
            let request = serde_json::json!({"query": query, "variables": variables}).to_string();
            let mut child = crate::ship::gh_command()?
                .current_dir(root)
                .args(["api", "graphql", "--input", "-"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write as _;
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
            let answer: serde_json::Value =
                serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
            match answer.get("errors") {
                Some(errors) => Err(format!("GraphQL: {errors}")),
                None => Ok(answer),
            }
        };
    setup::run(&graphql, owner, name, apply)
}
