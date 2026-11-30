//! The pull request performance comment (item 12 of #388): what CI's
//! `target-performance` job measured, posted as ONE comment under a hidden
//! marker and updated in place by later runs. Informational only: no gate,
//! baseline or threshold is read from it or changed by it.
//!
//! `make perf-comment` runs this as the last step of that job on pull requests. It reads
//! the run's `performance-report` artifact and the latest one from a `dev`
//! run whose `target-performance` job passed, renders one compact table, and
//! creates or rewrites the marked pull request comment. `PERF_COMMENT_PRINT=1`
//! prints the body instead of posting (local checks).
//!
//! The comment has two writers: this one, and the `game-score` job, which writes the game section
//! that comes first (`blocks`, `publish_game`). Each keeps the other's part as it finds it.
pub(crate) mod blocks;
mod reference;
mod render;
mod reports;
mod settle;
#[cfg(test)]
mod tests;

use crate::ship::git;
use render::Noise;
use reports::Report;
use serde::Deserialize;
use std::{fs, path::Path};

pub(crate) use reference::run as run_reference;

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

fn env_number(name: &str) -> Result<Option<u64>> {
    match std::env::var(name) {
        Ok(value) if !value.is_empty() => value
            .parse::<u64>()
            .map(Some)
            .map_err(|_| format!("{name}={value}: not a number")),
        _ => Ok(None),
    }
}

/// The run to describe: the workflow sets `AOE_RUN_ID`, a plain CI
/// environment also has `GITHUB_RUN_ID`.
fn run_id() -> Result<u64> {
    env_number("AOE_RUN_ID")?
        .or(env_number("GITHUB_RUN_ID")?)
        .ok_or_else(|| "AOE_RUN_ID is unset: no CI run to describe".to_owned())
}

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
}

/// The `dev` push runs whose performance job passed and uploaded the artifact,
/// newest first, at most `limit` of them. The run's overall conclusion is
/// irrelevant. Missing or expired artifacts fall through to earlier runs.
fn dev_reports(
    root: &Path,
    repo: &str,
    scratch: &Path,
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
        for run in runs.workflow_runs {
            if jobs(root, repo, run.id, None)?.iter().any(|job| {
                job.name == "target-performance" && job.conclusion.as_deref() == Some("success")
            }) && let Some(report) = report_of(root, repo, run.id, scratch)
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

/// Whole seconds between two RFC 3339 timestamps (`…Z`).
pub(crate) fn epoch_seconds(timestamp: &str) -> Option<i64> {
    let (date, time) = timestamp.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.split('-');
    let year: i64 = date.next()?.parse().ok()?;
    let month: i64 = date.next()?.parse().ok()?;
    let day: i64 = date.next()?.parse().ok()?;
    let mut time = time.split(':');
    let hour: i64 = time.next()?.parse().ok()?;
    let minute: i64 = time.next()?.parse().ok()?;
    let second: i64 = time.next().unwrap_or("0").split('.').next()?.parse().ok()?;
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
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

/// The job that runs this command, when the comment is a step of `target-performance`: its API
/// row has no end and no conclusion yet, so it is timed up to `now` and labelled with the status
/// its steps have so far (`job.status`). Any other unfinished job keeps no duration.
pub(crate) struct Running {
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
fn parse_jobs_at(text: &str, run: u64, running: Option<&Running>) -> Result<Vec<Job>> {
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

/// The comment to rewrite: one of the workflow's own comments that starts
/// with the hidden marker. Anyone can quote the marker in a comment; only the
/// bot's own comment is ever edited. `pages` is `gh api --paginate` output: one
/// JSON array per page, concatenated (the image's gh 2.23 has no `--slurp`).
/// Every such comment (id and body), oldest first. There is one unless two writers created one at
/// once.
fn own_comments(pages: &str) -> Result<Vec<(u64, String)>> {
    #[derive(Deserialize)]
    struct User {
        login: String,
    }
    #[derive(Deserialize)]
    struct Comment {
        id: u64,
        #[serde(default)]
        body: String,
        user: Option<User>,
    }
    let mut found = Vec::new();
    for page in serde_json::Deserializer::from_str(pages).into_iter::<Vec<Comment>>() {
        let page = page.map_err(|error| format!("comments: {error}"))?;
        found.extend(
            page.into_iter()
                .filter(|comment| {
                    comment
                        .user
                        .as_ref()
                        .is_some_and(|user| user.login == "github-actions[bot]")
                        && comment.body.starts_with(render::MARKER)
                })
                .map(|comment| (comment.id, comment.body)),
        );
    }
    found.sort_by_key(|(id, _)| *id);
    Ok(found)
}

/// The workflow's own comments of the pull request, oldest first.
fn existing_comments(root: &Path, repo: &str, pr: u64) -> Result<Vec<(u64, String)>> {
    let pages = gh_text(
        root,
        &[
            "api",
            "--paginate",
            &format!("repos/{repo}/issues/{pr}/comments?per_page=100"),
        ],
    )?;
    own_comments(&pages)
}

/// The `gh` arguments that update the existing comment in place, or create
/// it when no marked comment exists yet.
pub(crate) fn comment_args(
    existing: Option<u64>,
    repo: &str,
    pr: u64,
    body_file: &Path,
) -> Vec<String> {
    match existing {
        Some(id) => vec![
            "api".to_owned(),
            "--method".to_owned(),
            "PATCH".to_owned(),
            format!("repos/{repo}/issues/comments/{id}"),
            "-F".to_owned(),
            format!("body=@{}", body_file.display()),
        ],
        None => vec![
            "pr".to_owned(),
            "comment".to_owned(),
            pr.to_string(),
            "--repo".to_owned(),
            repo.to_owned(),
            "--body-file".to_owned(),
            body_file.display().to_string(),
        ],
    }
}

/// Writes the body into the comment `existing`, or into a new one; the id of the comment written,
/// when `gh` says it (a new comment is named by the URL `gh pr comment` prints).
fn upsert(
    root: &Path,
    repo: &str,
    pr: u64,
    existing: Option<u64>,
    body: &str,
) -> Result<Option<u64>> {
    let dir = tempfile::tempdir().map_err(|error| format!("temporary directory: {error}"))?;
    let file = dir.path().join("comment.md");
    fs::write(&file, body).map_err(|error| format!("{}: {error}", file.display()))?;
    let args = comment_args(existing, repo, pr, &file);
    let argv: Vec<&str> = args.iter().map(String::as_str).collect();
    let printed = gh_text(root, &argv)?;
    Ok(existing.or_else(|| comment_id(&printed)))
}

/// The id in `https://github.com/o/r/pull/7#issuecomment-123`, the last line `gh pr comment` prints.
fn comment_id(printed: &str) -> Option<u64> {
    printed
        .lines()
        .last()?
        .rsplit_once("#issuecomment-")?
        .1
        .trim()
        .parse()
        .ok()
}

fn delete_comment(root: &Path, repo: &str, id: u64) -> Result<()> {
    gh_text(
        root,
        &[
            "api",
            "--method",
            "DELETE",
            &format!("repos/{repo}/issues/comments/{id}"),
        ],
    )
    .map(|_| ())
}

pub(crate) fn run() -> Result<()> {
    let root = Path::new(".");
    let print = std::env::var("PERF_COMMENT_PRINT").ok().as_deref() == Some("1");
    let pr = env_number("AOE_PR_NUMBER")?;
    let run = run_id()?;
    let repo = git::origin_repository(root)?;
    let scratch = tempfile::tempdir().map_err(|error| format!("temporary directory: {error}"))?;
    let pr_report = report_of(root, &repo, run, scratch.path());
    let noise = Noise::load()?;
    let devs = dev_reports(root, &repo, scratch.path(), noise.dev_runs())?;
    let job_list = jobs(root, &repo, run, Running::from_env().as_ref())?;
    let wasm = reports::wasm_rule_at(Path::new("baselines/perf/wasm.json"));
    let numbers = render::comment(render::Input {
        repository: &repo,
        run,
        devs: &devs,
        pr: pr_report.as_ref(),
        jobs: &job_list,
        wasm,
        noise: &noise,
    });
    if print {
        println!(
            "{}",
            blocks::for_numbers_writer(&numbers, None, run, &job_list)
        );
        return Ok(());
    }
    let pr =
        pr.ok_or("AOE_PR_NUMBER is unset: posting the comment needs the pull request number")?;
    // The game section is the `game-score` job's: keep it as it stands.
    let own = blocks::numbers_of(&numbers);
    settle::write_twice(
        settle::Comments {
            read: &mut || existing_comments(root, &repo, pr),
            write: &mut |id, body| upsert(root, &repo, pr, id, body),
            delete: &mut |id| delete_comment(root, &repo, id),
        },
        &|existing| blocks::for_numbers_writer(&numbers, existing, run, &job_list),
        &|body| blocks::perf_of_run(body, run) == Some(own),
        settle::wait(),
    )?;
    println!("perf-comment: posted the performance comment on pull request #{pr}");
    Ok(())
}

/// The game section, written by the `game-score` job: the comment of the pull request gets it as
/// its first part, and keeps the performance numbers as they stand (or says why they are not
/// there). Without a pull request number (a push, a dispatch) nothing is posted.
pub(crate) fn publish_game(root: &Path, game: &str) -> Result<()> {
    let print = std::env::var("PERF_COMMENT_PRINT").ok().as_deref() == Some("1");
    let Some(pr) = env_number("AOE_PR_NUMBER")? else {
        return Ok(());
    };
    let repo = git::origin_repository(root)?;
    let run = run_id()?;
    let job_list = jobs(root, &repo, run, Running::from_env().as_ref())?;
    if print {
        println!("{}", blocks::for_game_writer(game, None, run, &job_list));
        return Ok(());
    }
    let own = game.trim();
    settle::write_twice(
        settle::Comments {
            read: &mut || existing_comments(root, &repo, pr),
            write: &mut |id, body| upsert(root, &repo, pr, id, body),
            delete: &mut |id| delete_comment(root, &repo, id),
        },
        &|existing| blocks::for_game_writer(game, existing, run, &job_list),
        &|body| blocks::game_of_run(body, run) == Some(own),
        settle::wait(),
    )?;
    println!("perf-comment: wrote the game section of the comment on pull request #{pr}");
    Ok(())
}
