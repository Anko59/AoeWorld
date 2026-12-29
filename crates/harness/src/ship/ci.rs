//! Follow CI for the checked-out commit and report a failed job immediately.
use super::{Result, gh, git};
use serde::Deserialize;
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
struct Report {
    status: String,
    conclusion: String,
    url: String,
    jobs: Vec<Job>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    database_id: u64,
    name: String,
    conclusion: String,
    url: String,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    name: String,
    conclusion: String,
}

pub(super) fn failed(conclusion: &str) -> bool {
    !matches!(conclusion, "" | "success" | "neutral" | "skipped")
}

fn latest(root: &Path, repo: &str, head: &str) -> Result<Option<Report>> {
    let run = gh(
        root,
        &[
            "run",
            "list",
            "--repo",
            repo,
            "--workflow",
            "ci.yml",
            "--commit",
            head,
            "--limit",
            "1",
            "--json",
            "databaseId",
            "--jq",
            ".[].databaseId",
        ],
    )?;
    if run.is_empty() {
        return Ok(None);
    }
    let report = gh(
        root,
        &[
            "run",
            "view",
            &run,
            "--repo",
            repo,
            "--json",
            "status,conclusion,url,jobs",
        ],
    )?;
    Ok(Some(serde_json::from_str(&report)?))
}

pub(super) fn watch(root: &Path, head: &str) -> Result<()> {
    let repo = git::origin_repository(root)?;
    let start = Instant::now();
    let mut last = String::new();
    let mut errors = 0;
    while start.elapsed() < Duration::from_secs(90 * 60) {
        match latest(root, &repo, head) {
            Err(e) if errors < 3 => {
                errors += 1;
                eprintln!("ship-watch: {e}");
            }
            Err(e) => return Err(e),
            Ok(None) => {
                errors = 0;
            }
            Ok(Some(run)) => {
                errors = 0;
                if let Some(job) = run.jobs.iter().find(|j| failed(&j.conclusion)) {
                    let step = job
                        .steps
                        .iter()
                        .find(|s| failed(&s.conclusion))
                        .map_or("", |s| s.name.as_str());
                    let tail = log_tail(root, job).unwrap_or_default();
                    return Err(
                        format!("CI failed: {} {step} {}\n{tail}", job.name, job.url).into(),
                    );
                }
                if run.status == "completed" {
                    if run.conclusion != "success" {
                        return Err(format!("CI {}: {}", run.conclusion, run.url).into());
                    }
                    println!("CI passed: {}", run.url);
                    return Ok(());
                }
                let done = run.jobs.iter().filter(|j| !j.conclusion.is_empty()).count();
                let line = format!("{done}/{} finished: {}", run.jobs.len(), run.url);
                if line != last {
                    eprintln!("ship-watch: {line}");
                    last = line;
                }
            }
        }
        thread::sleep(POLL);
    }
    Err(format!("CI did not finish in 90 minutes for {head} {last}").into())
}

/// `gh run view --log-failed` waits for the entire workflow. A finished job
/// already has its own log. Keep the bounded tail and never echo raw controls.
fn log_tail(root: &Path, job: &Job) -> Option<String> {
    use crate::process::{Cancellation, CaptureExit, capture_command};
    let (host, repository) = git::origin_host_repository(root).ok()?;
    let path = format!("repos/{repository}/actions/jobs/{}/logs", job.database_id);
    let mut command = crate::ship::gh_command().ok()?;
    command.current_dir(root).args([
        "api",
        "--hostname",
        &host,
        "--allow-escape-sequences",
        &path,
    ]);
    let output = capture_command(command, POLL, &Cancellation::default());
    if !matches!(output.exit, CaptureExit::Success) {
        return None;
    }
    let log = String::from_utf8_lossy(&output.stdout);
    let mut lines: Vec<_> = log.lines().collect();
    // Upload and checkout cleanup can bury the diagnostic under 90 more lines.
    if let Some(end) = lines
        .iter()
        .rposition(|line| line.contains("##[error]Process completed"))
    {
        lines.truncate(end + 1);
    }
    let mut tail =
        crate::ship::run::strip_ansi(&lines[lines.len().saturating_sub(40)..].join("\n"));
    tail.retain(|c| c == '\n' || c == '\t' || !c.is_control());
    (!tail.is_empty()).then_some(tail)
}
