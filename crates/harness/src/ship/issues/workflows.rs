//! Nightly check of workflow runs. Startup failures leave no job or check run.
use super::{AGENT_LABEL, Config, Result, Target, duplicate_index, routing, triage};
use serde::Deserialize;
use std::path::Path;

const STREAK: usize = 5;

#[derive(Deserialize)]
struct Page {
    total_count: usize,
    workflows: Vec<Workflow>,
}

#[derive(Deserialize)]
struct Workflow {
    id: u64,
    path: String,
    state: String,
}

#[derive(Deserialize)]
struct Runs {
    workflow_runs: Vec<Run>,
}

#[derive(Deserialize)]
struct Run {
    id: u64,
    conclusion: Option<String>,
}

fn failed(runs: &[Run]) -> bool {
    runs.len() == STREAK
        && runs.iter().all(|run| {
            matches!(
                run.conclusion.as_deref(),
                Some("failure" | "startup_failure" | "timed_out")
            )
        })
}

fn check(root: &Path, target: &Target, workflow: Workflow, config: &Config) -> Result<()> {
    let path = format!(
        "actions/workflows/{}/runs?status=completed&per_page={STREAK}",
        workflow.id
    );
    let runs = serde_json::from_str::<Runs>(&triage::api(root, target, &path)?)?.workflow_runs;
    if !failed(&runs) {
        return Ok(());
    }
    // A stable title keeps the same outage from generating a daily issue or comment.
    let title = format!(
        "Workflow failing repeatedly: {} ({})",
        workflow.path, workflow.id
    );
    let placement = routing::task_placement(config, "ci", "nightly")?;
    if let Some(index) = duplicate_index(&target.issues, &title) {
        // Creation may have succeeded before a placement request failed.
        let (owner, name) = crate::planning::repository(root)?;
        crate::planning::link::place(
            &|query, variables| crate::planning::graphql(root, query, variables),
            (&owner, &name),
            target.issues[index].number,
            &placement,
        )?;
        return Ok(());
    }
    let mut body = format!(
        "The last {STREAK} completed runs of `{}` failed. Check the run summaries for startup errors even when there are no jobs.\n\n",
        workflow.path
    );
    for run in runs {
        let link = triage::run_link(&target.repo, Some(&run.id.to_string()));
        body.push_str(&format!(
            "- [{}]({link})\n",
            run.conclusion.unwrap_or_default()
        ));
    }
    let (outcome, _) = target.file_in_tree(
        root,
        (&title, &[AGENT_LABEL.to_owned()], &body, &body),
        &placement,
        None,
    )?;
    println!("workflow monitor: {outcome}");
    Ok(())
}

pub(super) fn report(root: &Path, target: &Target) -> Result<()> {
    let config = Config::load(root)?;
    for page in 1.. {
        let path = format!("actions/workflows?per_page=100&page={page}");
        let listed: Page = serde_json::from_str(&triage::api(root, target, &path)?)?;
        if listed.workflows.is_empty() {
            break;
        }
        for workflow in listed.workflows.into_iter().filter(|w| w.state == "active") {
            let id = workflow.id;
            if let Err(error) = check(root, target, workflow, &config) {
                eprintln!("warning: could not check workflow {id}: {error}");
            }
        }
        if page * 100 >= listed.total_count {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/workflows.rs"]
mod tests;
