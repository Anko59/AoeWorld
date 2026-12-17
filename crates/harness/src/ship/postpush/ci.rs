//! CI on the commit ship actually pushed: one non-blocking observation at the end of the ship
//! ([`outcome`]), and `make ship-watch` ([`watch`]), which polls until the first job fails.
use super::{Result, api};
use crate::ship::git;
use serde::Deserialize;
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
struct Runs {
    workflow_runs: Vec<Run>,
}

#[derive(Deserialize)]
struct Run {
    id: u64,
    head_sha: String,
    html_url: String,
    #[serde(default)]
    status: String,
    conclusion: Option<String>,
}

#[derive(Deserialize)]
struct Jobs {
    jobs: Vec<Job>,
}

#[derive(Deserialize)]
struct Job {
    #[serde(default)]
    id: u64,
    name: String,
    status: String,
    conclusion: Option<String>,
    #[serde(default)]
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    name: String,
    conclusion: Option<String>,
}

/// A job that ended badly, with the steps that did.
struct Failed {
    id: u64,
    name: String,
    steps: Vec<String>,
}

#[derive(Default)]
struct State {
    run: Option<Run>,
    passed: usize,
    running: usize,
    failed: Vec<Failed>,
}

fn failed(conclusion: Option<&str>) -> bool {
    conclusion.is_some_and(|c| !matches!(c, "success" | "neutral" | "skipped"))
}

fn read(root: &Path, head: &str) -> Result<State> {
    crate::timeline::stage(
        root,
        "ci-state",
        serde_json::json!({"pushed_head":head}),
        || {
            let repository = git::origin_repository(root)?;
            let path = format!(
                "repos/{repository}/actions/workflows/ci.yml/runs?head_sha={head}&per_page=100"
            );
            let runs: Runs = serde_json::from_value(api(root, &[&path])?)?;
            // Ignore obsolete runs of the same head after a reship/reopen; also
            // verify the returned head rather than trusting the API filter alone.
            let run = runs
                .workflow_runs
                .into_iter()
                .filter(|r| r.head_sha == head)
                .max_by_key(|r| r.id);
            let Some(run) = run else {
                return Ok(State::default());
            };
            let path = format!(
                "repos/{repository}/actions/runs/{}/jobs?filter=latest&per_page=100",
                run.id
            );
            let pages: Vec<Jobs> =
                serde_json::from_value(api(root, &["--paginate", "--slurp", &path])?)?;
            let mut state = State::default();
            for job in pages.into_iter().flat_map(|page| page.jobs) {
                if job.status != "completed" || job.conclusion.is_none() {
                    state.running += 1;
                } else if failed(job.conclusion.as_deref()) {
                    let steps = job
                        .steps
                        .iter()
                        .filter(|step| failed(step.conclusion.as_deref()))
                        .map(|step| step.name.clone())
                        .collect();
                    state.failed.push(Failed {
                        id: job.id,
                        name: job.name,
                        steps,
                    });
                } else {
                    state.passed += 1;
                }
            }
            if state.failed.is_empty() && failed(run.conclusion.as_deref()) {
                state.failed.push(Failed {
                    id: 0,
                    name: format!(
                        "CI workflow ({})",
                        run.conclusion.as_deref().unwrap_or_default()
                    ),
                    steps: Vec::new(),
                });
            }
            state.run = Some(run);
            Ok(state)
        },
    )
}

impl State {
    fn summary(&self) -> String {
        let run = match &self.run {
            Some(run) if self.passed == 0 && self.running == 0 && self.failed.is_empty() => {
                return format!("CI: queued (run {})", run.id);
            }
            Some(run) => format!("run {}", run.id),
            None => return "CI: not started yet".into(),
        };
        format!(
            "CI: {} passed, {} running, {} failed ({run})",
            self.passed,
            self.running,
            self.failed.len()
        )
    }

    fn failures(&self) -> String {
        match &self.run {
            Some(run) if !self.failed.is_empty() => {
                let jobs: Vec<String> = self
                    .failed
                    .iter()
                    .map(|job| match job.steps.as_slice() {
                        [] => job.name.clone(),
                        steps => format!("{} (failed step: {})", job.name, steps.join(", ")),
                    })
                    .collect();
                format!(
                    "Failed jobs: {}\n{}\nRetry failed jobs: gh run rerun {} --failed",
                    jobs.join(", "),
                    run.html_url,
                    run.id
                )
            }
            _ => String::new(),
        }
    }

    /// The run itself completed, every job ended and none failed. The job list alone is not
    /// enough: jobs that depend on `select` (the `static` matrix) do not exist until it ends.
    fn passed_all(&self) -> bool {
        self.run
            .as_ref()
            .is_some_and(|run| run.status == "completed")
            && self.running == 0
            && self.passed > 0
            && self.failed.is_empty()
    }
}

/// Keep review failures as failures, and a completed CI failure cannot be a
/// successful ship. An API failure is explicit and does not claim CI passed.
pub(in crate::ship) fn outcome<T>(
    root: &Path,
    head: &str,
    grade: Option<u8>,
    result: Result<T>,
) -> Result<T> {
    let review = grade.map_or_else(|| "review unavailable".into(), |g| format!("review {g}/10"));
    // A busy lock keeps its type and its own line, so make ship exits 75 and a rerun finishes
    // the publication with the passed review (#1821).
    let result = match result {
        Err(error) if error.is::<crate::jobs::lock::Busy>() => {
            eprintln!("ship: {review}; the PR remains a draft until a rerun takes the lock");
            return Err(error);
        }
        other => other,
    };
    let state = match read(root, head) {
        Ok(state) => state,
        Err(error) => {
            let line = format!("{review} · CI: unavailable ({error})");
            return Err(match result {
                Err(error) => format!("{}\n{line}", after_draft(&error.to_string())),
                Ok(_) => format!("ship: review passed and auto-merge is armed; could not read CI for {head}; check CI and reship\n{line}"),
            }.into());
        }
    };
    let line = format!("{review} · {}", state.summary());
    eprintln!("ship: {line}");
    if state.running > 0 && state.failed.is_empty() {
        eprintln!(
            "ship: CI compiles and tests; `make ship-watch` (in the background) reports the first failed job as soon as it fails"
        );
    }
    let details = state.failures();
    match result {
        Err(error) => Err(format!("{}\n{line}\n{details}", after_draft(&error.to_string())).into()),
        Ok(_) if !state.failed.is_empty() => Err(format!(
            "ship: review passed and auto-merge is armed but CI failed; fix it and reship\n{line}\n{details}"
        ).into()),
        Ok(value) => Ok(value),
    }
}

fn after_draft(error: &str) -> String {
    error
        .replace("nothing was pushed", "the PR remains a draft")
        .replace("Nothing was pushed", "The PR remains a draft")
}

pub(in crate::ship) fn recorded_grade(root: &Path, branch: &str, head: &str) -> Option<u8> {
    crate::review::history(root, branch)
        .ok()?
        .into_iter()
        .filter(|r| r.head == head)
        .max_by_key(|r| r.finished)
        .map(|r| r.grade)
}

/// How often `watch` reads CI, and how long it waits for one.
pub(in crate::ship) const POLL: Duration = Duration::from_secs(20);
pub(in crate::ship) const LIMIT: Duration = Duration::from_secs(90 * 60);

/// `gh run view --log-failed` waits for the entire workflow. A finished job
/// already has its own log. Keep the bounded tail and never echo raw controls.
fn log_tail(root: &Path, job: &Failed) -> Option<String> {
    use crate::process::{Cancellation, CaptureExit, capture_command};
    if job.id == 0 {
        return None;
    }
    let (host, repository) = git::origin_host_repository(root).ok()?;
    let path = format!("repos/{repository}/actions/jobs/{}/logs", job.id);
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

/// `make ship-watch`: read CI of `head` every `poll` until a job fails (an error naming the job,
/// its failed step and the end of its log, while the other jobs still run), every job passed
/// (`Ok`), or `limit` passed. The agent learns of a compile or lint error when its job ends.
pub(in crate::ship) fn watch(
    root: &Path,
    head: &str,
    poll: Duration,
    limit: Duration,
) -> Result<()> {
    let started = Instant::now();
    let mut last = String::new();
    let mut unreadable = 0;
    loop {
        match read(root, head) {
            Ok(state) => {
                unreadable = 0;
                let line = state.summary();
                if line != last {
                    eprintln!("ship-watch: {line}");
                    last = line;
                }
                if let Some(first) = state.failed.first() {
                    let tail = log_tail(root, first)
                        .map(|log| format!("\n--- {} (up to 40 lines) ---\n{log}", first.name))
                        .unwrap_or_default();
                    return Err(format!("CI failed: {}{tail}", state.failures()).into());
                }
                if state.passed_all() {
                    eprintln!("ship-watch: every CI job passed");
                    return Ok(());
                }
            }
            Err(error) if unreadable < 3 => {
                unreadable += 1;
                eprintln!("ship-watch: could not read CI ({error}); retrying");
            }
            Err(error) => return Err(format!("could not read CI for {head}: {error}").into()),
        }
        if started.elapsed() >= limit {
            return Err(match last.as_str() {
                "CI: not started yet" => format!("no CI run for {head} after {}s", limit.as_secs()),
                state => format!("{state}: still running after {}s", limit.as_secs()),
            }
            .into());
        }
        thread::sleep(poll);
    }
}
