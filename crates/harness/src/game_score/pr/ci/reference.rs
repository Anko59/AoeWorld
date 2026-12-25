//! The reference a push to `dev` leaves for pull requests: the results-cache entry of its game
//! state (`cache::Entry`), uploaded as the artifact `game-score-<first 16 digits of the key>`. The
//! name holds the key, so the entry of a game state is one call away, whichever commit of `dev`
//! played it, and a pull request whose merge base has that key does not build and play it again.
use super::super::{BoxError, cache};
use serde::Deserialize;
use std::{fs, path::Path};

/// The file of the artifact.
pub(super) const FILE: &str = "entry.json";

/// The name of the artifact that holds the entry of the game state `key`.
pub(super) fn artifact_name(key: &str) -> String {
    format!("game-score-{}", &key[..16.min(key.len())])
}

#[derive(Deserialize)]
struct Listing {
    artifacts: Vec<Artifact>,
}

#[derive(Deserialize)]
struct Artifact {
    name: String,
    expired: bool,
    workflow_run: Option<WorkflowRun>,
}

#[derive(Deserialize)]
struct WorkflowRun {
    id: u64,
    head_branch: Option<String>,
    repository_id: Option<u64>,
    head_repository_id: Option<u64>,
}

impl WorkflowRun {
    /// A run of the repository's own `dev`: a fork's branch named `dev` is not one.
    fn is_dev(&self) -> bool {
        self.head_branch.as_deref() == Some("dev")
            && self.repository_id.is_some()
            && self.repository_id == self.head_repository_id
    }
}

/// The newest run of `dev` whose artifact `name` has not expired, from the answer of GitHub's
/// artifact listing (newest first). Only the repository's own `dev` is trusted: a pull request's own
/// entry is the result of code nobody has merged, and a fork can name a branch `dev`.
pub(super) fn dev_run(listing: &str, name: &str) -> Result<Option<u64>, BoxError> {
    let listing: Listing = serde_json::from_str(listing)?;
    Ok(listing
        .artifacts
        .into_iter()
        .filter(|artifact| artifact.name == name && !artifact.expired)
        .filter_map(|artifact| artifact.workflow_run)
        .find(|run| run.is_dev())
        .map(|run| run.id))
}

/// The entry of `key` made by a run of `dev`, saved into the results cache at `results`. `false`
/// when no such artifact exists (it expired, or `dev` has not played that game state yet). With a
/// `revision` only the entry that very commit made is taken. An error leaves the cache as it was.
pub(super) fn fetch(
    gh: &dyn Fn(&[&str]) -> Result<String, BoxError>,
    repository: &str,
    (key, revision): (&str, Option<&str>),
    results: &Path,
) -> Result<bool, BoxError> {
    let name = artifact_name(key);
    let listing = gh(&[
        "api",
        &format!("repos/{repository}/actions/artifacts?name={name}&per_page=30"),
    ])?;
    let Some(run) = dev_run(&listing, &name)? else {
        return Ok(false);
    };
    let directory = tempfile::tempdir()?;
    gh(&[
        "run",
        "download",
        &run.to_string(),
        "--repo",
        repository,
        "--name",
        &name,
        "--dir",
        &directory.path().display().to_string(),
    ])?;
    let entry: cache::Entry =
        serde_json::from_str(&fs::read_to_string(directory.path().join(FILE))?)?;
    if entry.key != key {
        return Err(format!(
            "the artifact {name} of run {run} holds the entry {}",
            entry.key
        )
        .into());
    }
    if let Some(revision) = revision.filter(|revision| *revision != entry.revision) {
        return Err(format!(
            "the artifact {name} of run {run} was made from {}, not {revision}",
            entry.revision
        )
        .into());
    }
    cache::store(results, &entry)?;
    Ok(true)
}

/// The names of the reference artifacts `dev` left, newest first, from GitHub's artifact listing.
pub(super) fn dev_names(listing: &str) -> Result<Vec<(String, u64)>, BoxError> {
    let listing: Listing = serde_json::from_str(listing)?;
    Ok(listing
        .artifacts
        .into_iter()
        .filter(|artifact| artifact.name.starts_with("game-score-") && !artifact.expired)
        .filter_map(|artifact| {
            let run = artifact.workflow_run?;
            run.is_dev().then_some((artifact.name, run.id))
        })
        .collect())
}

/// Every reference entry `dev` still holds (the artifacts are kept 30 days), downloaded: the
/// history a limit stands on (`limits`).
pub(super) fn history(root: &Path, repository: &str) -> Result<Vec<cache::Entry>, BoxError> {
    let mut entries = Vec::new();
    for page in 1..=10 {
        let listing = crate::ship::gh(
            root,
            &[
                "api",
                &format!("repos/{repository}/actions/artifacts?per_page=100&page={page}"),
            ],
        )?;
        let names = dev_names(&listing)?;
        let last = serde_json::from_str::<Listing>(&listing)?.artifacts.len() < 100;
        for (name, run) in names {
            let directory = tempfile::tempdir()?;
            crate::ship::gh(
                root,
                &[
                    "run",
                    "download",
                    &run.to_string(),
                    "--repo",
                    repository,
                    "--name",
                    &name,
                    "--dir",
                    &directory.path().display().to_string(),
                ],
            )?;
            entries.push(serde_json::from_str(&fs::read_to_string(
                directory.path().join(FILE),
            )?)?);
        }
        if last {
            break;
        }
    }
    Ok(entries)
}

#[cfg(test)]
#[path = "tests/reference.rs"]
mod tests;
