//! `site collect`: adds what GitHub knows now to the history (docs/site.md#the-collector).
//! It runs in one job of `.github/workflows/site.yml`, after a push to `dev` and
//! on schedule, one run at a time, never for a pull request; it reads GitHub and
//! the `dev` log and writes only the files of [`super::store::SOURCES`].
//!
//! Every read is bounded: runs already stored with a final result are not read
//! again, and pull requests and comments are read from a cursor (the newest
//! stored time) onwards, so a run after one push makes a handful of calls.
pub(crate) mod branch;
mod comments;
mod nights;
mod pulls;
mod runs;
mod stages;
#[cfg(test)]
mod tests;
mod unseen;

use super::{
    changes::{notes, stills},
    store::{self, Row},
};
use std::{io::Read, path::Path};

pub(crate) type Result<T> = std::result::Result<T, String>;

/// One `gh api <path>` read.
pub(crate) type Fetch<'a, T> = Box<dyn Fn(&str) -> Result<T> + 'a>;
/// One `git <args>` read.
pub(crate) type Git<'a> = Box<dyn Fn(&[&str]) -> Result<String> + 'a>;

/// Reads of GitHub and git, as functions so the tests can answer them.
pub(crate) struct Reader<'a> {
    pub(crate) repository: String,
    /// `gh api <path>`, parsed as JSON.
    pub(crate) json: Fetch<'a, serde_json::Value>,
    /// `gh api <path>`, raw bytes (artifact archives).
    pub(crate) bytes: Fetch<'a, Vec<u8>>,
    /// `git <args>` in the checkout of `dev`.
    pub(crate) git: Git<'a>,
}

impl Reader<'_> {
    /// Every page of a list endpoint whose items are under `field` (or the
    /// top-level array when `field` is empty), up to `pages` pages of 100.
    pub(crate) fn pages(
        &self,
        path: &str,
        field: &str,
        pages: usize,
    ) -> Result<Vec<serde_json::Value>> {
        self.pages_until(path, field, pages, |_| false)
    }

    /// [`Self::pages`], stopping after the page that holds an item for which
    /// `stop` is true (a list sorted newest first, read down to a cursor).
    pub(crate) fn pages_until(
        &self,
        path: &str,
        field: &str,
        pages: usize,
        stop: impl Fn(&serde_json::Value) -> bool,
    ) -> Result<Vec<serde_json::Value>> {
        let mut out = Vec::new();
        for page in 1..=pages {
            let sep = if path.contains('?') { '&' } else { '?' };
            let value = (self.json)(&format!("{path}{sep}per_page=100&page={page}"))?;
            let batch = if field.is_empty() {
                value
            } else {
                value.get(field).cloned().unwrap_or_default()
            };
            let batch = batch.as_array().cloned().unwrap_or_default();
            let done = batch.len() < 100 || batch.iter().any(&stop);
            out.extend(batch);
            if done {
                break;
            }
        }
        Ok(out)
    }
}

/// The one file of a zip archive whose name ends with `suffix`.
pub(crate) fn unzip(bytes: &[u8], suffix: &str) -> Option<String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).ok()?;
        if !entry.name().ok()?.ends_with(suffix) {
            continue;
        }
        let mut text = String::new();
        entry.take(64 << 20).read_to_string(&mut text).ok()?;
        return Some(text);
    }
    None
}

/// Commit (full id) to its UTC time, for every commit of `origin/dev`.
pub(crate) fn dev_commits(reader: &Reader) -> Result<std::collections::HashMap<String, String>> {
    // Unix seconds: `%cI` carries the committer's offset, which the ISO reader refuses.
    let log = (reader.git)(&["log", "--format=%H %ct", "origin/dev"])?;
    Ok(log
        .lines()
        .filter_map(|line| {
            let (sha, when) = line.split_once(' ')?;
            let seconds = when.trim().parse::<i64>().ok()?;
            Some((sha.to_owned(), crate::ci_report::calendar::iso(seconds)))
        })
        .collect())
}

/// The day `days` before the newest stored time of `source`, or `default`.
pub(crate) fn since(rows: &[Row], source: store::Source, days: i64, default: &str) -> String {
    rows.iter()
        .filter_map(|r| r.get(source.time)?.as_str())
        .max()
        .and_then(crate::perf_comment::epoch_seconds)
        .map(|s| crate::ci_report::calendar::iso(s - days * 86_400)[..10].to_owned())
        .unwrap_or_else(|| default.to_owned())
}

/// Collects every source into the history in `data`; a source that fails is
/// reported and the others still run. Fails when any source failed.
pub(crate) fn run(root: &Path, data: &Path, reader: &Reader) -> Result<()> {
    let names = super::game::places(
        &std::fs::read_to_string(root.join("gates/benchmark/pool.json")).unwrap_or_default(),
    );
    let tracked = super::game::tracked(
        &std::fs::read_to_string(root.join("gates/benchmark/rows.json"))
            .map_err(|e| e.to_string())?,
    )?;
    let commits = dev_commits(reader)?;
    seed(reader, data)?;
    let mut failed = Vec::new();
    let mut save = |source: store::Source, rows: Result<Vec<Row>>| match rows
        .and_then(|rows| store::append(data, source, rows))
    {
        Ok(changed) => println!(
            "site collect: {}: {changed} new or changed rows",
            source.name
        ),
        Err(error) => {
            eprintln!("site collect: {}: {error}", source.name);
            failed.push(source.name);
        }
    };
    // A run is stored only once its artifacts were read: a stored run with a
    // final result is never read again, so a failed read holds every new run
    // back for the next collection.
    let stored_runs = store::read(data, store::CI_RUNS)?;
    let artifacts = runs::fetch(reader, &stored_runs).and_then(|new_runs| {
        let stage_rows = stages::rows(reader, &new_runs, &commits, &tracked, &names)?;
        let daily = stages::daily(reader, &new_runs, &names)?;
        Ok((new_runs, stage_rows, daily))
    });
    match artifacts {
        Ok((new_runs, stage_rows, daily)) => {
            save(store::STAGE_ROWS, Ok(stage_rows));
            save(store::DAILY_COUNTS, Ok(daily));
            let rows = runs::rows(&new_runs);
            let all_runs = store::merge(store::CI_RUNS, stored_runs, rows.clone());
            save(store::CI_RUNS, Ok(rows));
            save(store::CI_JOBS, Ok(runs::job_days(&all_runs)));
        }
        Err(error) => save(
            store::CI_RUNS,
            Err(format!(
                "{error}; no run is stored, the next collection reads them again"
            )),
        ),
    }
    let client = store::read(data, store::CLIENT_ROWS)?;
    save(
        store::CLIENT_ROWS,
        comments::rows(reader, &client, &commits),
    );
    save(
        store::PULLS,
        pulls::rows(reader, &store::read(data, store::PULLS)?),
    );
    save(
        store::NOTES,
        notes::rows(reader, &store::read(data, store::NOTES)?),
    );
    save(
        store::UNSEEN,
        unseen::rows(reader, &store::read(data, store::UNSEEN)?, &commits),
    );
    save(
        store::NIGHTS,
        nights::rows(reader, &store::read(data, store::NIGHTS)?),
    );
    if let Err(error) = stills::make(&store::read(data, store::NOTES)?, data) {
        eprintln!("site collect: stills: {error}");
        failed.push("stills");
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("site collect: failed: {}", failed.join(", ")))
    }
}

/// The draft release that holds the first metrics page's files (collected
/// from 3 December 2026 by the orchestrator session), seeding an empty history.
pub(crate) const SEED_RELEASE: &str = "site-backfill";

/// Seeds an empty history from the assets of the draft release
/// [`SEED_RELEASE`], once: a history with any stage row is never seeded again.
/// No such release, or a published one, seeds nothing.
pub(crate) fn seed(reader: &Reader, data: &Path) -> Result<()> {
    if !store::read(data, store::STAGE_ROWS)?.is_empty() {
        return Ok(());
    }
    let releases = reader.pages(&format!("repos/{}/releases", reader.repository), "", 3)?;
    let Some(release) = releases
        .iter()
        .find(|r| r.get("name").and_then(serde_json::Value::as_str) == Some(SEED_RELEASE))
    else {
        println!(
            "site collect: no {SEED_RELEASE} release, the history starts from what GitHub still keeps"
        );
        return Ok(());
    };
    if release.get("draft").and_then(serde_json::Value::as_bool) != Some(true) {
        return Err(format!(
            "release {SEED_RELEASE} is not a draft; refusing it"
        ));
    }
    let dir = data.join(".seed");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for asset in release
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        let (Some(id), Some(name)) = (
            asset.get("id").and_then(serde_json::Value::as_u64),
            asset.get("name").and_then(serde_json::Value::as_str),
        ) else {
            continue;
        };
        if !super::backfill::FILES
            .iter()
            .any(|(file, ..)| *file == name)
        {
            continue;
        }
        let bytes = (reader.bytes)(&format!("repos/{}/releases/assets/{id}", reader.repository))?;
        std::fs::write(dir.join(name), bytes).map_err(|e| e.to_string())?;
    }
    let seeded = super::backfill::run(&dir, data);
    let _ = std::fs::remove_dir_all(&dir);
    seeded
}

/// The real reader: `gh` with the selected account, git in `root`.
pub(crate) fn reader(root: &Path) -> Result<Reader<'_>> {
    let repository = crate::ship::git::origin_repository(root).map_err(|e| e.to_string())?;
    let bytes = move |path: &str| -> Result<Vec<u8>> {
        let mut command = crate::ship::gh_command()?;
        command.current_dir(root).args(["api", path]);
        if path.contains("/releases/assets/") {
            command.args(["-H", "Accept: application/octet-stream"]);
        }
        let output = command.output().map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(format!(
                "gh api {path}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    };
    Ok(Reader {
        repository,
        json: Box::new(move |path| {
            let bytes = bytes(path)?;
            serde_json::from_slice(&bytes).map_err(|e| format!("gh api {path}: {e}"))
        }),
        bytes: Box::new(bytes),
        git: Box::new(move |args| crate::ship::git::git(root, args).map_err(|e| e.to_string())),
    })
}
