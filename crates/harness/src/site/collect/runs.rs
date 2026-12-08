//! Runs of `ci.yml` on `dev` and the time of their jobs.
use super::{Reader, Result};
use crate::site::store::{self, Row};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Job {
    pub(crate) name: String,
    pub(crate) conclusion: String,
    pub(crate) minutes: Option<f64>,
    pub(crate) started: String,
    pub(crate) completed: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub(crate) id: u64,
    pub(crate) event: String,
    pub(crate) created: String,
    pub(crate) sha: String,
    pub(crate) status: String,
    pub(crate) conclusion: String,
    pub(crate) title: String,
    pub(crate) jobs: Vec<Job>,
}

impl Run {
    pub(crate) fn finished(&self) -> bool {
        self.status == "completed"
    }
}

fn minutes(start: &str, end: &str) -> Option<f64> {
    let a = crate::perf_comment::epoch_seconds(start)?;
    let b = crate::perf_comment::epoch_seconds(end)?;
    Some(((b - a) as f64 / 6.0).round() / 10.0)
}

fn text(value: &Value, field: &str) -> String {
    value
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

/// Runs on dev created since the cursor that are not stored with a final
/// result, each with its jobs (one more call per run).
pub(crate) fn fetch(reader: &Reader, stored: &[Row]) -> Result<Vec<Run>> {
    let source = store::CI_RUNS;
    let since = super::since(stored, source, 1, "2026-12-03");
    let done: std::collections::HashSet<String> = stored
        .iter()
        .filter(|r| {
            matches!(
                r.get("result").and_then(Value::as_str),
                Some("success" | "failure" | "cancelled" | "skipped")
            )
        })
        .filter_map(|r| store::key_of(r, "run"))
        .collect();
    let path = format!(
        "repos/{}/actions/workflows/ci.yml/runs?branch=dev&created=%3E%3D{since}",
        reader.repository
    );
    let mut runs = Vec::new();
    for run in reader.pages(&path, "workflow_runs", 10)? {
        let Some(id) = run.get("id").and_then(Value::as_u64) else {
            continue;
        };
        if done.contains(&id.to_string()) {
            continue;
        }
        let jobs_path = format!("repos/{}/actions/runs/{id}/jobs", reader.repository);
        let jobs = reader
            .pages(&jobs_path, "jobs", 2)?
            .iter()
            .map(|job| Job {
                name: text(job, "name"),
                conclusion: text(job, "conclusion"),
                minutes: minutes(&text(job, "started_at"), &text(job, "completed_at")),
                started: text(job, "started_at"),
                completed: text(job, "completed_at"),
            })
            .collect();
        runs.push(Run {
            id,
            event: text(&run, "event"),
            created: text(&run, "created_at"),
            sha: text(&run, "head_sha"),
            status: text(&run, "status"),
            conclusion: text(&run, "conclusion"),
            title: text(&run, "display_title"),
            jobs,
        });
    }
    Ok(runs)
}

/// One `ci_runs` row per run, as the first page had them, plus each job's minutes.
pub(crate) fn rows(runs: &[Run]) -> Vec<Row> {
    runs.iter()
        .filter_map(|run| {
            let done: Vec<&Job> = run.jobs.iter().filter(|j| j.minutes.is_some()).collect();
            let longest = done.iter().max_by(|a, b| a.minutes.partial_cmp(&b.minutes).unwrap_or(std::cmp::Ordering::Equal));
            let first = done.iter().map(|j| j.started.as_str()).min();
            let last = done.iter().map(|j| j.completed.as_str()).max();
            let mut failed: Vec<&str> = run
                .jobs
                .iter()
                .filter(|j| j.conclusion == "failure" && j.name != "required")
                .map(|j| j.name.as_str())
                .collect();
            failed.sort_unstable();
            failed.dedup();
            let result = if run.conclusion.is_empty() { &run.status } else { &run.conclusion };
            let row = json!({
                "run": run.id,
                "when": crate::perf_comment::epoch_seconds(&run.created).map(crate::ci_report::calendar::iso).unwrap_or_else(|| run.created.clone()),
                "sha": run.sha.chars().take(8).collect::<String>(),
                "event": run.event,
                "result": result,
                "minutes": first.zip(last).and_then(|(a, b)| minutes(a, b)),
                "longest_job": longest.map(|j| j.name.clone()),
                "longest_minutes": longest.and_then(|j| j.minutes),
                "failed_jobs": failed.join(", "),
                "title": run.title.chars().take(90).collect::<String>(),
                "jobs": run.jobs.iter().filter(|j| j.conclusion == "success" || j.conclusion == "failure")
                    .filter_map(|j| Some(json!({"name": j.name, "minutes": j.minutes?}))).collect::<Vec<_>>(),
            });
            row.as_object().cloned()
        })
        .collect()
}

fn base_name(name: &str) -> &str {
    match name.rsplit_once(" (") {
        Some((base, rest))
            if rest
                .trim_end_matches(')')
                .chars()
                .all(|c| c.is_ascii_digit()) =>
        {
            base
        }
        _ => name,
    }
}

/// Median minutes of each job per day, from the stored runs on pushes that
/// carry their jobs (the backfill's days carry none and keep their rows).
pub(crate) fn job_days(runs: &[Row]) -> Vec<Row> {
    let mut per_day: BTreeMap<(String, String), Vec<f64>> = BTreeMap::new();
    for run in runs
        .iter()
        .filter(|r| r.get("event").and_then(Value::as_str) == Some("push"))
    {
        let day = run
            .get("when")
            .and_then(Value::as_str)
            .unwrap_or("")
            .get(..10)
            .unwrap_or("")
            .to_owned();
        for job in run
            .get("jobs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = base_name(job.get("name").and_then(Value::as_str).unwrap_or(""));
            let Some(spent) = job.get("minutes").and_then(Value::as_f64) else {
                continue;
            };
            if name.is_empty() || name == "required" || name == "select" {
                continue;
            }
            per_day
                .entry((day.clone(), name.to_owned()))
                .or_default()
                .push(spent);
        }
    }
    per_day
        .into_iter()
        .filter_map(|((day, job), mut values)| {
            values.sort_by(f64::total_cmp);
            let n = values.len();
            let median = if n % 2 == 1 { values[n / 2] } else { (values[n / 2 - 1] + values[n / 2]) / 2.0 };
            json!({"id": format!("{day}|{job}"), "day": day, "job": job, "median_minutes": (median * 10.0).round() / 10.0, "jobs": n})
                .as_object()
                .cloned()
        })
        .collect()
}
