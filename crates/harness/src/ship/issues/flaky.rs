//! Flaky e2e tests found by the nightly triage: a test that CI recorded as flaky (it failed,
//! then passed on its one immediate retry) in three runs within seven days gets an issue.
//!
//! The record is `reports/e2e/*.flaky.jsonl` of each CI e2e shard, uploaded as the artifact
//! `e2e-flaky-<shard>` (kept 14 days) only when a shard saw a flake.
use super::{AGENT_LABEL, Config, FLAKY_MARKER, Result, Target, triage::run_link};
use crate::gates::flaky::date;
use crate::planning::link::Placement;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

/// Runs that must flag a test within the window for it to be reported.
const THRESHOLD: usize = 3;
const WINDOW_DAYS: i64 = 7;
const ARTIFACT_PREFIX: &str = "e2e-flaky-";
const PAGE_CAP: u32 = 30;
const ZIP_LIMIT: u64 = 1 << 20;

#[derive(Debug, Deserialize)]
struct Page {
    artifacts: Vec<Artifact>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Artifact {
    id: u64,
    name: String,
    #[serde(default)]
    expired: bool,
    created_at: String,
    workflow_run: Option<Run>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Run {
    id: u64,
}

/// One line of a `.flaky.jsonl` file; the other fields are for people.
#[derive(Debug, Deserialize)]
struct Line {
    test: String,
    project: String,
    #[serde(default)]
    error: String,
}

/// A test flagged flaky by one artifact (one shard of one run attempt).
#[derive(Debug, PartialEq)]
struct Flag {
    test: String,
    project: String,
    error: String,
    artifact: u64,
    run: Option<u64>,
}

/// A test flagged in at least [`THRESHOLD`] artifacts.
#[derive(Debug, PartialEq)]
struct Repeat {
    test: String,
    project: String,
    runs: Vec<Option<u64>>,
    errors: Vec<String>,
}

fn today() -> Result<i64> {
    Ok(i64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / 86_400,
    )?)
}

/// The flaky-record artifacts created within the window, newest first as listed.
fn recent(artifacts: &[Artifact], today: i64) -> Vec<&Artifact> {
    artifacts
        .iter()
        .filter(|artifact| {
            artifact.name.starts_with(ARTIFACT_PREFIX)
                && !artifact.expired
                && artifact
                    .created_at
                    .get(..10)
                    .and_then(|day| date(day).ok())
                    .is_some_and(|day| (0..=WINDOW_DAYS).contains(&(today - day)))
        })
        .collect()
}

/// The flags in an artifact's zip: every `.flaky.jsonl` entry, line by line.
fn flags(artifact: &Artifact, zip: &[u8]) -> Result<Vec<Flag>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip))?;
    let mut found = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        if !entry.name()?.ends_with(".flaky.jsonl") {
            continue;
        }
        let mut text = String::new();
        entry.take(ZIP_LIMIT).read_to_string(&mut text)?;
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let line: Line = serde_json::from_str(line)?;
            found.push(Flag {
                test: line.test,
                project: line.project,
                error: line.error,
                artifact: artifact.id,
                run: artifact.workflow_run.as_ref().map(|run| run.id),
            });
        }
    }
    Ok(found)
}

/// Tests flagged by at least [`THRESHOLD`] different artifacts, in name order.
fn repeated(flags: &[Flag]) -> Vec<Repeat> {
    let mut by_test: BTreeMap<(&str, &str), Vec<&Flag>> = BTreeMap::new();
    for flag in flags {
        by_test
            .entry((&flag.test, &flag.project))
            .or_default()
            .push(flag);
    }
    by_test
        .into_iter()
        .filter_map(|((test, project), flags)| {
            let artifacts: BTreeSet<_> = flags.iter().map(|flag| flag.artifact).collect();
            (artifacts.len() >= THRESHOLD).then(|| Repeat {
                test: test.to_owned(),
                project: project.to_owned(),
                runs: flags
                    .iter()
                    .map(|flag| flag.run)
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                errors: flags
                    .iter()
                    .map(|flag| flag.error.clone())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            })
        })
        .collect()
}

fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// The key that finds the open issue of a test whatever the project, the run or the night:
/// the spec file and the test title, as recorded.
fn key(repeat: &Repeat) -> String {
    plain(&repeat.test).replace("-->", "--")
}

/// The planning-tree placement of a flaky-test report (docs/planning.md#filing): a Bug under
/// the Goal of area `ci` (`gates/issues.json`), Area ci, Source `agent`, Priority P2.
fn placement(goal: u64) -> Placement {
    Placement {
        kind: Some("Bug".to_owned()),
        parent: Some(goal),
        fields: [("Area", "ci"), ("Source", "agent"), ("Priority", "P2")]
            .map(|(field, value)| (field.to_owned(), value.to_owned()))
            .to_vec(),
        status: Some("Backlog".to_owned()),
    }
}

/// The issue title (stable, so a later night comments instead of opening another), its
/// body (ending in the `<!-- flaky: key -->` marker the next night finds it by), and the note
/// a later night adds.
fn text(repeat: &Repeat, repo: &str, flagged: usize) -> (String, String, String) {
    let title = format!(
        "{}{} [{}]",
        crate::planning::next::FLAKY_PREFIX,
        plain(&repeat.test),
        repeat.project
    );
    let mut runs = String::new();
    for run in repeat.runs.iter().take(10) {
        runs.push_str(&format!(
            "- {}\n",
            run_link(repo, run.map(|id| id.to_string()).as_deref())
        ));
    }
    let mut errors = String::new();
    for error in repeat.errors.iter().take(5) {
        errors.push_str(&format!("- `{}`\n", plain(error).replace('`', "'")));
    }
    let facts = format!(
        "Project: {}.\n\nFlagged flaky {flagged} times in the last {WINDOW_DAYS} days: it failed, then passed on \
         its one immediate retry, so the runs below did not fail.\n\nRuns:\n{runs}\nFirst errors:\n{errors}",
        repeat.project
    );
    let body = format!(
        "{facts}\nFind the cause from a failed run's trace, fix the test or the product, and \
         prove it with the `e2e-repeat` workflow (docs/flaky-tests.md): 30 passes in a row on \
         the project.\n\n{FLAKY_MARKER}{} -->",
        key(repeat)
    );
    (title, body, format!("Flagged again.\n\n{facts}"))
}

fn gh_bytes(root: &Path, host: &str, endpoint: &str) -> Result<Vec<u8>> {
    let output = Command::new("gh")
        .current_dir(root)
        .args(["api", "--hostname", host, endpoint])
        .env_remove("GH_HOST")
        .env_remove("GH_REPO")
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "gh api {endpoint}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(output.stdout)
}

/// The flaky-record artifacts of the window, newest first, from GitHub.
fn list(root: &Path, target: &Target, path: &str, today: i64) -> Result<Vec<Artifact>> {
    let mut found = Vec::new();
    for page in 1..=PAGE_CAP {
        let endpoint = format!("repos/{path}/actions/artifacts?per_page=100&page={page}");
        let listed: Page = serde_json::from_slice(&gh_bytes(root, &target.host, &endpoint)?)?;
        // The listing is newest first: a page that ends before the window ends the search.
        let ends_before = listed.artifacts.last().is_none_or(|artifact| {
            artifact
                .created_at
                .get(..10)
                .and_then(|day| date(day).ok())
                .is_some_and(|day| today - day > WINDOW_DAYS)
        });
        found.extend(listed.artifacts);
        if ends_before {
            break;
        }
    }
    Ok(recent(&found, today).into_iter().cloned().collect())
}

/// Opens or comments on one issue per test flagged in three runs within seven days.
pub(super) fn report(root: &Path) -> Result<()> {
    let target = Target::load(root)?;
    let goal = Config::load(root)?.goal("ci")?;
    let path = target
        .repo
        .split_once('/')
        .map_or(target.repo.as_str(), |(_, path)| path)
        .to_owned();
    let mut found = Vec::new();
    for artifact in list(root, &target, &path, today()?)? {
        let zip = gh_bytes(
            root,
            &target.host,
            &format!("repos/{path}/actions/artifacts/{}/zip", artifact.id),
        )?;
        found.extend(flags(&artifact, &zip)?);
    }
    // One issue per test: a test flaky in two projects is reported once (the key has no project).
    let mut filed = BTreeSet::new();
    let mut failures = Vec::new();
    for repeat in repeated(&found) {
        if !filed.insert(key(&repeat)) {
            continue;
        }
        let flagged = found
            .iter()
            .filter(|flag| flag.test == repeat.test && flag.project == repeat.project)
            .map(|flag| flag.artifact)
            .collect::<BTreeSet<_>>()
            .len();
        let (title, body, note) = text(&repeat, &target.repo, flagged);
        let labels = [AGENT_LABEL.to_owned()];
        // One test's failure does not stop the night's other reports.
        let outcome = match target.file_in_tree(
            root,
            (&title, &labels, &body, &note),
            &placement(goal),
            Some(&key(&repeat)),
        ) {
            Ok((outcome, _)) => outcome,
            Err(error) => {
                eprintln!("flaky: {title}: {error}");
                failures.push(title);
                continue;
            }
        };
        println!("flaky: {title}: {outcome}");
    }
    println!(
        "flaky: {} test flag(s) in the last {WINDOW_DAYS} days, {} reported",
        found.len(),
        repeated(&found).len()
    );
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} flaky report(s) failed: {}",
            failures.len(),
            failures.join("; ")
        )
        .into())
    }
}

#[cfg(test)]
#[path = "tests/flaky.rs"]
mod tests;
