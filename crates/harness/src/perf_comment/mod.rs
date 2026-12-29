//! One comment per merged pull request from the trusted dev push.
//! The trusted bumps job already has permission to write on pull requests.
pub(crate) mod browser;
pub(crate) mod reports;
#[cfg(test)]
mod tests;

use crate::{
    game_score::pr::{Outcome, ci::join},
    ship::{gh, git::git},
};
use serde::Deserialize;
use std::{fs, path::Path};

const MARKER: &str = "<!-- aoe-perf-comment -->";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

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

/// The comment to rewrite: one of the workflow's own comments that starts
/// with the hidden marker. Anyone can quote the marker in a comment; only the
/// bot's own comment is ever edited. `pages` is `gh api --paginate` output: one
/// JSON array per page, concatenated (the image's gh 2.23 has no `--slurp`).
fn existing(pages: &str) -> Result<Option<u64>> {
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
    for page in serde_json::Deserializer::from_str(pages).into_iter::<Vec<Comment>>() {
        if let Some(comment) = page?.into_iter().find(|c| {
            c.user
                .as_ref()
                .is_some_and(|user| user.login == "github-actions[bot]")
                && c.body.starts_with(MARKER)
        }) {
            return Ok(Some(comment.id));
        }
    }
    Ok(None)
}

fn upsert(root: &Path, repo: &str, pr: u64, body: &str) -> Result<()> {
    let path = format!("repos/{repo}/issues/{pr}/comments");
    let pages = gh(
        root,
        &["api", "--paginate", &format!("{path}?per_page=100")],
    )?;
    let (method, endpoint) = match existing(&pages)? {
        Some(id) => ("PATCH", format!("repos/{repo}/issues/comments/{id}")),
        None => ("POST", path),
    };
    gh(
        root,
        &[
            "api",
            "--method",
            method,
            &endpoint,
            "-f",
            &format!("body={body}"),
        ],
    )?;
    Ok(())
}

/// GitHub appends the PR number to the squash subject. Ignore references
/// elsewhere in a title and never take a PR number from an artifact.
fn merged(subject: &str) -> Option<u64> {
    subject
        .strip_suffix(')')?
        .rsplit_once(" (#")?
        .1
        .parse()
        .ok()
}

fn body(
    repo: &str,
    id: u64,
    base: &str,
    head: &str,
    stages: &[(String, Option<Outcome>)],
) -> String {
    let mut text = format!(
        "{MARKER}\n## Game performance\n\n[Dev batch](https://github.com/{repo}/compare/{base}...{head}) · [stage reports](https://github.com/{repo}/actions/runs/{id})\n\nChanges include **all merges** in this batch. Positive instruction changes mean more work per tick.\n"
    );
    for (stage, result) in stages {
        let Some(result) = result else {
            text.push_str(&format!(
                "\n- **{stage}** · Stage left no outcome, see the run."
            ));
            continue;
        };
        let cost = result
            .tick_cost
            .as_deref()
            .unwrap_or("No comparable tick count.");
        text.push_str(&format!("\n- **{stage}** · {cost}"));
        let drops = result.drops();
        if !drops.is_empty() {
            text.push_str(&format!(" Worse beyond spread — {drops}."));
        }
        if result.fault.is_some() {
            text.push_str(" Stage failed, see the run.");
        }
    }
    text
}

pub(crate) fn publish(root: &Path, options: join::Options) -> Result<()> {
    let stages = join::read(options)?;
    let outcomes = || stages.iter().filter_map(|(_, o)| o.as_ref());
    let base = outcomes()
        .find_map(|o| o.base.as_deref())
        .ok_or("no dev comparison base in stage reports")?;
    let event: serde_json::Value =
        serde_json::from_slice(&fs::read(std::env::var("GITHUB_EVENT_PATH")?)?)?;
    let run = &event["workflow_run"];
    let repo = std::env::var("GITHUB_REPOSITORY")?;
    let head = run["head_sha"].as_str().ok_or("missing dev revision")?;
    let id = run["id"].as_u64().ok_or("missing dev run")?;
    if run["event"] != "push"
        || run["head_branch"] != "dev"
        || run["head_repository"]["full_name"] != repo
        || ![base, head]
            .iter()
            .all(|sha| sha.len() == 40 && sha.bytes().all(|c| c.is_ascii_hexdigit()))
        || outcomes().any(|o| o.ran && (o.head != head || o.base.as_deref() != Some(base)))
    {
        return Err("unrelated stage reports".into());
    }
    git(root, &["merge-base", "--is-ancestor", base, head])?;
    let subjects = git(
        root,
        &[
            "log",
            "--first-parent",
            "--format=%s",
            &format!("{base}..{head}"),
        ],
    )?;
    let text = body(&repo, id, base, head, &stages);
    let mut failed = Vec::new();
    for pr in subjects.lines().filter_map(merged) {
        if let Err(error) = upsert(root, &repo, pr, &text) {
            failed.push(format!("performance comment on #{pr}: {error}"));
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("\n").into())
    }
}
