//! The read-only game-score job collects published client artifacts and job durations.
//! The PR writer needs no access to Actions or the measured files.
use super::{epoch_seconds, render, reports, reports::Report};
use serde::Deserialize;
use std::{fs, path::Path};

pub(crate) struct Job {
    pub(crate) name: String,
    pub(crate) conclusion: Option<String>,
    pub(crate) seconds: Option<u64>,
}

type Result<T> = std::result::Result<T, String>;

/// `ship::gh` with this module's `String` error type.
fn gh_text(root: &Path, args: &[&str]) -> Result<String> {
    crate::ship::gh(root, args).map_err(|error| error.to_string())
}

const WORKFLOW: &str = "ci.yml";
const DEV_BRANCH: &str = "dev";
/// The dev runs tried before giving up: cancelled runs crowd the list.
const DEV_RUN_CANDIDATES: usize = 50;
const DEV_RUN_PAGE_SIZE: usize = 10;
const ARTIFACT: &str = "performance-report";

fn download(root: &Path, repo: &str, run: u64, dir: &Path) -> Result<()> {
    gh_text(
        root,
        &[
            "run",
            "download",
            &run.to_string(),
            "--repo",
            repo,
            "--name",
            ARTIFACT,
            "--dir",
            &dir.display().to_string(),
        ],
    )
    .map(|_| ())
    .map_err(|error| format!("run {run}: no {ARTIFACT} artifact ({error})"))
}

/// The measured report of one run, downloaded into `scratch/run-{id}`.
fn report_of(root: &Path, repo: &str, run: u64, scratch: &Path) -> Option<Report> {
    let dir = scratch.join(format!("run-{run}"));
    download(root, repo, run, &dir).ok()?;
    reports::read(&dir).ok()
}

#[derive(Deserialize)]
struct DevRunsJson {
    workflow_runs: Vec<DevRunJson>,
}

#[derive(Deserialize)]
struct DevRunJson {
    id: u64,
    status: String,
    conclusion: Option<String>,
}

/// The `dev` push runs whose performance job passed and uploaded the artifact,
/// newest first, at most `limit` of them. The run's overall conclusion is
/// irrelevant. Missing or expired artifacts fall through to earlier runs.
fn dev_reports(
    root: &Path,
    repo: &str,
    scratch: &Path,
    current: u64,
    limit: usize,
) -> Result<Vec<(u64, Report)>> {
    let mut reports = Vec::new();
    for page in 1..=DEV_RUN_CANDIDATES.div_ceil(DEV_RUN_PAGE_SIZE) {
        if reports.len() >= limit {
            break;
        }
        let text = gh_text(
            root,
            &[
                "api",
                &format!(
                    "repos/{repo}/actions/workflows/{WORKFLOW}/runs?branch={DEV_BRANCH}&event=push&per_page={DEV_RUN_PAGE_SIZE}&page={page}"
                ),
            ],
        )?;
        let runs: DevRunsJson =
            serde_json::from_str(&text).map_err(|error| format!("dev runs: {error}"))?;
        let last_page = runs.workflow_runs.len() < DEV_RUN_PAGE_SIZE;
        for run in runs.workflow_runs.into_iter().filter(|r| {
            r.id < current
                && r.status == "completed"
                && r.conclusion.as_deref() != Some("cancelled")
        }) {
            if jobs(root, repo, run.id, None)
                .unwrap_or_default()
                .iter()
                .any(|job| {
                    job.name == "target-performance" && job.conclusion.as_deref() == Some("success")
                })
                && let Some(report) = report_of(root, repo, run.id, scratch)
            {
                reports.push((run.id, report));
                if reports.len() >= limit {
                    return Ok(reports);
                }
            }
        }
        if last_page {
            break;
        }
    }
    Ok(reports)
}

pub(crate) fn format_duration(seconds: u64) -> String {
    let (minutes, rest) = (seconds / 60, seconds % 60);
    if minutes >= 60 {
        format!("{}h{:02}m", minutes / 60, minutes % 60)
    } else if minutes > 0 {
        format!("{minutes}m{rest:02}s")
    } else {
        format!("{rest}s")
    }
}

#[derive(Deserialize)]
struct JobsJson {
    jobs: Vec<JobJson>,
}

/// One job as the REST API lists it. `gh run view --json jobs` is not used:
/// the gh of the orchestrator image (2.23) reports the run's end as every
/// job's `completedAt`.
#[derive(Deserialize)]
struct JobJson {
    name: String,
    conclusion: Option<String>,
    started_at: Option<String>,
    completed_at: Option<String>,
}

/// The job that runs this command, when the comment is a step of `game-score`: its API
/// row has no end and no conclusion yet, so it is timed up to `now` and labelled with the status
/// its steps have so far (`job.status`). Any other unfinished job keeps no duration.
pub(super) struct Running {
    pub(crate) job: String,
    pub(crate) status: String,
    pub(crate) now: i64,
}

impl Running {
    /// `GITHUB_JOB` names the job, `AOE_JOB_STATUS` is the workflow's `job.status`.
    fn from_env() -> Option<Self> {
        let job = std::env::var("GITHUB_JOB")
            .ok()
            .filter(|job| !job.is_empty())?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
        Some(Self {
            job,
            status: std::env::var("AOE_JOB_STATUS").unwrap_or_default(),
            now,
        })
    }
}

fn wall_seconds(job: &JobJson, running: Option<&Running>) -> Option<u64> {
    let start = epoch_seconds(job.started_at.as_deref()?)?;
    let end = match (&job.completed_at, running) {
        (Some(end), _) => epoch_seconds(end)?,
        (None, Some(running)) if running.job == job.name && job.conclusion.is_none() => running.now,
        (None, _) => return None,
    };
    u64::try_from(end.saturating_sub(start)).ok()
}

/// The jobs of `repos/{repo}/actions/runs/{run}/jobs` with their wall time.
pub(super) fn parse_jobs_at(text: &str, run: u64, running: Option<&Running>) -> Result<Vec<Job>> {
    let parsed: JobsJson =
        serde_json::from_str(text).map_err(|error| format!("run {run}: jobs: {error}"))?;
    Ok(parsed
        .jobs
        .into_iter()
        .map(|job| {
            let this = running.filter(|running| running.job == job.name);
            let conclusion = match (&job.conclusion, this) {
                (None, Some(running)) if running.status == "failure" => Some("failure".to_owned()),
                _ => job.conclusion.clone(),
            };
            Job {
                seconds: wall_seconds(&job, running),
                name: job.name,
                conclusion,
            }
        })
        .collect())
}

fn jobs(root: &Path, repo: &str, run: u64, running: Option<&Running>) -> Result<Vec<Job>> {
    let text = gh_text(
        root,
        &[
            "api",
            &format!("repos/{repo}/actions/runs/{run}/jobs?per_page=100"),
        ],
    )?;
    parse_jobs_at(&text, run, running)
}

pub(crate) fn prepare() -> Result<()> {
    let root = Path::new(".");
    let repo = std::env::var("GITHUB_REPOSITORY").map_err(|e| e.to_string())?;
    let run = std::env::var("GITHUB_RUN_ID")
        .ok()
        .and_then(|id| id.parse().ok())
        .ok_or("missing run id")?;
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let measured = report_of(root, &repo, run, scratch.path());
    let noise = render::Noise::load()?;
    let devs =
        dev_reports(root, &repo, scratch.path(), run, noise.dev_runs()).unwrap_or_else(|error| {
            eprintln!("No previous reports: {error}");
            Vec::new()
        });
    let job_list = jobs(root, &repo, run, Running::from_env().as_ref()).unwrap_or_else(|error| {
        eprintln!("Job durations unavailable: {error}");
        Vec::new()
    });
    let text = render::comment(render::Input {
        repository: &repo,
        run,
        devs: &devs,
        pr: measured.as_ref(),
        jobs: &job_list,
        wasm: reports::wasm_rule_at(Path::new("baselines/perf/wasm.json")),
        noise: &noise,
    });
    fs::create_dir_all("reports/game-stages").map_err(|e| e.to_string())?;
    fs::write("reports/game-stages/client.md", text).map_err(|e| e.to_string())
}
