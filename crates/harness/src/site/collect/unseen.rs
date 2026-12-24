//! The measurements of unseen play (`site/unseen`): the artifact `fidelity` of any
//! workflow's run on `dev`, so that the runner may live in whichever suits it.
use super::{Reader, Result, stages};
use crate::site::{
    store::{self, Row},
    unseen,
};
use serde_json::Value;
use std::collections::HashMap;

/// Whether an artifact comes from a run of this repository's `dev`: a pull
/// request, or a fork whose branch is called `dev`, may upload the same name.
fn from_dev(artifact: &Value, commits: &HashMap<String, String>) -> bool {
    let run = artifact.get("workflow_run");
    let of = |field: &str| run.and_then(|run| run.get(field));
    of("head_branch").and_then(Value::as_str) == Some("dev")
        && of("repository_id").is_some()
        && of("repository_id") == of("head_repository_id")
        && of("head_sha")
            .and_then(Value::as_str)
            .is_some_and(|sha| commits.contains_key(sha))
}

/// New rows since a day before the newest stored one, and the rows they make old.
pub(crate) fn rows(
    reader: &Reader,
    stored: &[Row],
    commits: &HashMap<String, String>,
) -> Result<Vec<Row>> {
    let since = super::since(stored, store::UNSEEN, 1, "2026-12-24");
    let path = format!(
        "repos/{}/actions/artifacts?name={}",
        reader.repository,
        unseen::ARTIFACT
    );
    let created = |a: &Value| {
        a.get("created_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let mut found = reader.pages_until(&path, "artifacts", 5, |a| created(a) < since)?;
    found.retain(|a| {
        created(a) >= since
            && a.get("expired").and_then(Value::as_bool) != Some(true)
            && from_dev(a, commits)
    });
    // Oldest first: a revision measured twice keeps its later measurement.
    found.sort_by_key(created);
    let mut new: Vec<Row> = Vec::new();
    for artifact in &found {
        let Some(id) = artifact.get("id").and_then(Value::as_u64) else {
            continue;
        };
        if let Some(file) = stages::file(reader, id, unseen::FILE)? {
            new = store::merge(store::UNSEEN, new, unseen::rows(&file));
        }
    }
    Ok(unseen::with_older_slim(stored, new))
}
