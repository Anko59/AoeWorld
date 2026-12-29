//! The state of CI on `dev`, kept in one tracking issue that is edited in place.
//!
//! After a push or the daily full run of `ci.yml` on `dev` ends, `make dev-ci-status` reads
//! GitHub's latest completed runs of that workflow and rewrites the issue named by `dev_ci`
//! in `gates/issues.json`: red with the failed jobs, their first failed step, the failing
//! lines of their log and the commits since the last green run, or green with the run that
//! cleared it. It reads the state from GitHub rather than from the event that woke it, so a
//! replaced or out-of-order job writes the same issue. It never adds a comment. The static checks
//! of each merge ([`super::dev_checks`]) have their own part, and turn the issue red as well.
use super::{
    Result, Target, dev_checks,
    routing::Config,
    triage::{self, RunJob},
};
use serde::Deserialize;
use std::path::Path;

/// Completed runs read from GitHub, newest first: enough to find the last green one.
const RUNS_PER_PAGE: u32 = 60;
/// Commits listed in the issue, and the characters kept of each subject.
const COMMIT_LINES: usize = 25;
/// The compare API's page size for a range: its maximum.
const PAGE: usize = 100;
const SUBJECT_CHARS: usize = 100;
const TITLE_GREEN: &str = "CI on dev: green";
const MARKER: &str = "<!-- aoe-dev-ci: ";

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(super) struct Run {
    pub(super) id: u64,
    pub(super) run_number: u64,
    event: String,
    #[serde(default)]
    pub(super) conclusion: Option<String>,
    head_sha: String,
    created_at: String,
    html_url: String,
    /// The subject of the pushed commit.
    #[serde(default)]
    pub(super) display_title: String,
}

#[derive(Deserialize)]
pub(super) struct Runs {
    pub(super) workflow_runs: Vec<Run>,
}

/// What the latest completed run says, with the run on the other side of the last change.
#[derive(Debug, PartialEq)]
pub(super) enum Status<'a> {
    Red {
        latest: &'a Run,
        green: Option<&'a Run>,
    },
    Green {
        latest: &'a Run,
        red: Option<&'a Run>,
    },
}

/// The status from `runs` in any order: only pushes and the scheduled run count (a dispatch
/// or a pull request does not say what `dev` is), and only a run that ended in success or
/// failure (a cancelled run says nothing).
pub(super) fn status(runs: &[Run]) -> Option<Status<'_>> {
    let mut counted: Vec<&Run> = runs
        .iter()
        .filter(|run| matches!(run.event.as_str(), "push" | "schedule"))
        .filter(|run| matches!(run.conclusion.as_deref(), Some("success" | "failure")))
        .collect();
    counted.sort_by_key(|run| std::cmp::Reverse(run.run_number));
    let latest = *counted.first()?;
    let failed = latest.conclusion.as_deref() == Some("failure");
    let other = counted
        .iter()
        .skip(1)
        .copied()
        .find(|run| (run.conclusion.as_deref() == Some("failure")) != failed);
    Some(if failed {
        Status::Red {
            latest,
            green: other,
        }
    } else {
        Status::Green { latest, red: other }
    })
}

/// The daily run a green push does not clear. A push to `dev` leaves out the jobs that run after
/// merge only (`native-coverage`, `qualification`, `exhaustive`; docs/ci-selection.md), so a green
/// push proves nothing about a daily run that failed in one of them: that run stays the latest word
/// until a later daily run passes. A daily run that failed only in
/// jobs a push runs is cleared by a green push, as before.
fn held_by_daily<'a>(
    root: &Path,
    target: &Target,
    runs: &'a [Run],
    status: &Status<'_>,
) -> Result<Option<&'a Run>> {
    let Status::Green { latest, .. } = status else {
        return Ok(None);
    };
    let counted = |run: &&Run| {
        run.event == "schedule" && matches!(run.conclusion.as_deref(), Some("success" | "failure"))
    };
    let Some(daily) = runs.iter().filter(counted).max_by_key(|run| run.run_number) else {
        return Ok(None);
    };
    if latest.event != "push"
        || daily.conclusion.as_deref() != Some("failure")
        || daily.run_number > latest.run_number
    {
        return Ok(None);
    }
    let left_out = ["native-coverage", "qualification", "exhaustive"];
    let jobs = triage::fetch_jobs(root, target, &daily.id.to_string())?;
    Ok(jobs
        .iter()
        .any(|job| job.failed() && left_out.contains(&job.name.as_str()))
        .then_some(daily))
}

/// One commit of the range since the last green run.
#[derive(Debug, PartialEq)]
pub(super) struct Commit {
    sha: String,
    subject: String,
    author: String,
}

#[derive(Deserialize)]
struct Compare {
    #[serde(default)]
    total_commits: usize,
    #[serde(default)]
    commits: Vec<CompareCommit>,
}

#[derive(Deserialize)]
struct CompareCommit {
    sha: String,
    commit: CommitBody,
    author: Option<Login>,
}

#[derive(Deserialize)]
struct CommitBody {
    message: String,
    author: Option<Person>,
}

#[derive(Deserialize)]
struct Person {
    name: String,
}

#[derive(Deserialize)]
struct Login {
    login: String,
}

pub(super) fn plain(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control() && *c != '`')
        .take(limit)
        .collect()
}

/// The commits of a compare document, newest first, and how many the range holds.
pub(super) fn commits(raw: &str) -> Result<(Vec<Commit>, usize)> {
    let compare: Compare = serde_json::from_str(raw)?;
    let total = compare.total_commits.max(compare.commits.len());
    let listed = compare
        .commits
        .into_iter()
        .rev()
        .map(|entry| Commit {
            sha: entry.sha.chars().take(7).collect(),
            subject: plain(
                entry.commit.message.lines().next().unwrap_or(""),
                SUBJECT_CHARS,
            ),
            author: entry
                .author
                .map(|login| login.login)
                .or_else(|| entry.commit.author.map(|person| person.name))
                .map(|name| plain(&name, 40))
                .unwrap_or_default(),
        })
        .collect();
    Ok((listed, total))
}

pub(super) fn run_line(run: &Run) -> String {
    let when = run
        .created_at
        .get(..16)
        .unwrap_or(&run.created_at)
        .replace('T', " ");
    let kind = if run.event == "schedule" {
        "the daily full run"
    } else {
        "a push"
    };
    let sha: String = run.head_sha.chars().take(7).collect();
    format!(
        "[run {}]({}) ({kind}, `{sha}`, {when} UTC)",
        run.run_number, run.html_url
    )
}

fn marker(run: &Run, state: &str) -> String {
    format!("{MARKER}{} {state} -->", run.id)
}

/// The run id and state a body was written for, from its last marker.
pub(super) fn written_for(body: &str) -> Option<(u64, &str)> {
    let rest = body.rsplit_once(MARKER)?.1.split_once(" -->")?.0;
    let (id, state) = rest.split_once(' ')?;
    Some((id.parse().ok()?, state))
}

const FOOTER: &str = "This issue is edited in place by `make dev-ci-status` after every push and \
daily full run of `ci.yml` on `dev` (docs/issues.md); it never gets a comment per failure.";

/// The red issue: the failed jobs (`failed`, already described) and the commits since the last green run.
pub(super) fn red_body(
    latest: &Run,
    green: Option<&Run>,
    range: &(Vec<Commit>, usize),
    failed: &str,
    complete: bool,
) -> String {
    let mut body = format!(
        "### The latest run of `ci.yml` is red\n\nLatest failed run: {}\n",
        run_line(latest)
    );
    match green {
        Some(green) => body.push_str(&format!("Last green run: {}\n", run_line(green))),
        None => body.push_str(
            "Last green run: none among the latest completed runs, so the range below is unknown.\n",
        ),
    }
    let (listed, total) = range;
    if green.is_some() {
        body.push_str(&format!("\nCommits since the last green run ({total}):\n"));
        for commit in listed.iter().take(COMMIT_LINES) {
            body.push_str(&format!(
                "- `{}` {} ({})\n",
                commit.sha, commit.subject, commit.author
            ));
        }
        if *total > COMMIT_LINES.min(listed.len()) {
            body.push_str(&format!(
                "- and {} more\n",
                total - COMMIT_LINES.min(listed.len())
            ));
        }
    }
    body.push_str(&format!(
        "\nFailed jobs of the latest run:\n{failed}\n{FOOTER}\n"
    ));
    // Without the failed jobs the run is not recorded as written: the next job writes it again.
    if complete {
        body.push_str(&format!("\n{}\n", marker(latest, "red")));
    }
    body
}

/// The green issue: the run that cleared it, and the last red one.
pub(super) fn green_body(latest: &Run, red: Option<&Run>) -> String {
    let mut body = format!(
        "### The latest run of `ci.yml` is green\n\nLatest run: {}\n",
        run_line(latest)
    );
    if let Some(red) = red {
        body.push_str(&format!("Last red run: {}\n", run_line(red)));
    }
    body.push_str(&format!("\n{FOOTER}\n\n{}\n", marker(latest, "green")));
    body
}

#[derive(Deserialize)]
struct Snapshot {
    state: String,
    #[serde(default)]
    body: Option<String>,
}

/// The failed jobs of `run`, each described by the nightly triage; the aggregate `required`
/// job only when nothing else failed, since it fails with every other job. A jobs list GitHub
/// cannot give is an error (the job fails and a retry fills it in); a run that lists no failed
/// job gets a placeholder and `false`, so the issue is not marked as written for it.
pub(super) fn failed_jobs(root: &Path, target: &Target, run: &Run) -> Result<(String, bool)> {
    let jobs: Vec<RunJob> = triage::fetch_jobs(root, target, &run.id.to_string())?
        .into_iter()
        .filter(RunJob::failed)
        .collect();
    let others = jobs.iter().any(|job| job.name != "required");
    let mut text = String::new();
    for job in jobs.iter().filter(|job| !others || job.name != "required") {
        text.push_str(&triage::describe(root, target, job));
    }
    if text.is_empty() {
        return Ok((
            "- [ ] the run failed; GitHub lists no failed job (yet)\n".to_owned(),
            false,
        ));
    }
    Ok((text, true))
}

/// The commits since the last green run, newest first, from the compare API, which lists a range
/// oldest first and 30 at a time: one call learns the size, then the last page or two hold the
/// newest commits (up to the 25 the issue lists).
fn range_commits(
    root: &Path,
    target: &Target,
    green: &Run,
    latest: &Run,
) -> Result<(Vec<Commit>, usize)> {
    let range = format!("compare/{}...{}", green.head_sha, latest.head_sha);
    let first = triage::api(root, target, &format!("{range}?per_page=1&page=1"))?;
    let total = serde_json::from_str::<Compare>(&first)?.total_commits;
    let pages = total.div_ceil(PAGE).max(1);
    let mut commits_json: serde_json::Value = serde_json::from_str(&triage::api(
        root,
        target,
        &format!("{range}?per_page={PAGE}&page={pages}"),
    )?)?;
    let mut have = commits_json["commits"].as_array().map_or(0, Vec::len);
    if have < COMMIT_LINES && pages > 1 {
        let earlier: serde_json::Value = serde_json::from_str(&triage::api(
            root,
            target,
            &format!("{range}?per_page={PAGE}&page={}", pages - 1),
        )?)?;
        let mut merged = earlier["commits"].as_array().cloned().unwrap_or_default();
        merged.extend(
            commits_json["commits"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
        );
        have = merged.len();
        commits_json["commits"] = serde_json::Value::Array(merged);
    }
    commits_json["total_commits"] = serde_json::json!(total.max(have));
    commits(&commits_json.to_string())
}

fn drops(root: &Path) -> Result<()> {
    let mut notes = Vec::new();
    let mut stages = Vec::new();
    for stage in ["early", "middle", "late"] {
        let path = root.join(format!(
            "reports/game-stages/game-stage-{stage}/outcome.json"
        ));
        if !path.try_exists()? {
            continue;
        }
        let outcome: crate::game_score::pr::Outcome =
            serde_json::from_slice(&std::fs::read(path)?)?;
        let rows = outcome.drops();
        if !rows.is_empty() {
            notes.push(format!(
                "* `{}` against `{}` · {rows}",
                outcome.head,
                outcome.base.as_deref().unwrap_or("unknown")
            ));
        }
        stages.push((stage, outcome));
    }
    if let Err(error) = crate::perf_comment::publish(root, &stages) {
        eprintln!("performance comment: {error}");
    }
    if !notes.is_empty() {
        let title = "Game performance on dev dropped beyond the measured spread";
        let body = notes.join("\n");
        Target::load(root)?.file(root, title, &["next".to_owned()], &body, &body)?;
    }
    Ok(())
}

pub(in crate::ship) fn execute(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err("make dev-ci-status is available only to the main session and CI".into());
    }
    status_issue(root)?;
    if std::env::var("GITHUB_EVENT_NAME").as_deref() == Ok("workflow_run") {
        drops(root)?;
    }
    Ok(())
}

fn status_issue(root: &Path) -> Result<()> {
    let number = Config::load(root)?.dev_ci;
    let target = Target::direct(root)?;
    let endpoint = format!(
        "actions/workflows/ci.yml/runs?branch=dev&status=completed&per_page={RUNS_PER_PAGE}"
    );
    let runs: Runs = serde_json::from_str(&triage::api(root, &target, &endpoint)?)?;
    let all = &runs.workflow_runs;
    let held = match status(all) {
        Some(current) => held_by_daily(root, &target, all, &current)?,
        None => None,
    };
    let earlier: Vec<Run>;
    let current = match held {
        Some(daily) => {
            earlier = all
                .iter()
                .filter(|run| run.run_number <= daily.run_number)
                .cloned()
                .collect();
            status(&earlier)
        }
        None => status(all),
    };
    let Some(status) = current else {
        println!("dev-ci-status: no completed push or scheduled run of ci.yml on dev yet");
        return Ok(());
    };
    let (title, body, state, latest) = match status {
        Status::Green { latest, red } => (TITLE_GREEN, green_body(latest, red), "green", latest),
        Status::Red { latest, green } => {
            let range = match green {
                Some(green) => range_commits(root, &target, green, latest)?,
                None => (Vec::new(), 0),
            };
            let (failed, complete) = failed_jobs(root, &target, latest)?;
            (
                "CI on dev: red",
                red_body(latest, green, &range, &failed, complete),
                "red",
                latest,
            )
        }
    };
    let merges = dev_checks::fetch(root, &target)?;
    let checks = dev_checks::checks(&merges);
    let red = state == "red" || checks.is_red();
    let title = if red { "CI on dev: red" } else { title };
    let number_text = number.to_string();
    let issue: Snapshot = serde_json::from_str(&target.gh(
        root,
        &["issue", "view", &number_text, "--json", "state,body"],
        None,
    )?)?;
    let written = issue.body.as_deref().unwrap_or_default();
    let told = written_for(written) == Some((latest.id, state)) && checks.told_by(written);
    if told && (!red || issue.state == "OPEN") {
        println!(
            "dev-ci-status: #{number} already says {state} for run {}",
            latest.run_number
        );
        return Ok(());
    }
    let body = checks.section(root, &target)? + &body;
    target.gh(
        root,
        &[
            "issue",
            "edit",
            &number_text,
            "--title",
            title,
            "--body-file",
            "-",
        ],
        Some(body.as_bytes()),
    )?;
    // A red dev reopens a closed tracking issue, which notifies its subscribers.
    if red && issue.state != "OPEN" {
        target.gh(root, &["issue", "reopen", &number_text], None)?;
    }
    println!(
        "dev-ci-status: #{number} now says {state} for run {}, static checks {} (edited in place)",
        latest.run_number,
        if checks.is_red() { "red" } else { "not red" }
    );
    Ok(())
}

#[cfg(test)]
#[path = "tests/dev_ci.rs"]
mod tests;
