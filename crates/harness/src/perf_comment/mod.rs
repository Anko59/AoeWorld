//! The full game and client report of a dev run, written to its step summary.
pub(crate) mod browser;
mod collect;
mod render;
pub(crate) mod reports;
#[cfg(test)]
mod tests;

use crate::{
    game_score::{
        pr::ci::{cost_range, join},
        stages::Stages,
    },
    ship::{gh, git::git},
};
use std::{fs, path::Path};

pub(crate) const GAME_BEGIN: &str = "<!-- aoe-game-score -->";
pub(crate) const GAME_END: &str = "<!-- /aoe-game-score -->";
use collect::{Job, format_duration};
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

/// Keep the authors' notes beside the measurements, without requiring a
/// particular syntax or allowing Markdown from a PR to act as the bot.
fn notes(description: &str) -> String {
    description
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("game-score:"))
        .map(|line| {
            line.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn annotations(root: &Path, repo: &str, prs: &[u64]) -> String {
    let mut text = String::new();
    for pr in prs {
        match gh(
            root,
            &[
                "api",
                &format!("repos/{repo}/pulls/{pr}"),
                "--jq",
                ".body // empty",
            ],
        ) {
            Ok(body) => {
                let lines = notes(&body);
                if !lines.is_empty() {
                    text.push_str(&format!("\n#{pr}\n<pre>{lines}</pre>\n"));
                }
            }
            Err(error) => eprintln!("Cannot read notes for #{pr}: {error}"),
        }
    }
    text
}

fn parts(stages: &Stages, outcomes: &join::Outcomes) -> Vec<(String, String)> {
    stages
        .stages
        .iter()
        .zip(outcomes)
        .map(|(stage, (name, result))| {
            let heading = format!("#### The {name} stage (game tick {})", stage.tick);
            let section = match result {
                Some(outcome) => outcome
                    .section
                    .trim_start_matches("### Real-map games")
                    .trim(),
                None => "Stage left no outcome. The job failed or was cancelled.",
            };
            (name.clone(), format!("{heading}\n\n{section}"))
        })
        .collect()
}

struct Batch<'a> {
    repo: &'a str,
    id: u64,
    base: &'a str,
    head: &'a str,
    prs: &'a [u64],
}

fn body(batch: Batch<'_>, parts: &[(&str, &str)], range: &str, client: &str) -> String {
    let Batch {
        repo,
        id,
        base,
        head,
        prs,
    } = batch;
    let numbers = prs
        .iter()
        .map(|pr| format!("#{pr}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut text = format!(
        "{}<!-- aoe-dev-batch {head} -->\n[Dev batch](https://github.com/{repo}/compare/{base}...{head}) · [run {id}](https://github.com/{repo}/actions/runs/{id})\n\nMeasured together · {numbers}\n\nThe numbers cover all merges in this batch. Each stage compares the same saved position on dev before and after the batch.\n\n{GAME_BEGIN}\n### Real-map games\n\n{range}\n",
        render::HEADER
    );
    for (_, section) in parts {
        text.push('\n');
        text.push_str(section);
        text.push('\n');
    }
    text.push_str(&format!("{GAME_END}\n\n{client}"));
    text
}

pub(crate) fn summary(root: &Path, options: join::Options) -> Result<()> {
    if std::env::var("GITHUB_REF")? != "refs/heads/dev" {
        return Err("performance summaries only run on dev".into());
    }
    let repo = std::env::var("GITHUB_REPOSITORY")?;
    let head = std::env::var("GITHUB_SHA")?;
    let id = std::env::var("GITHUB_RUN_ID")?.parse()?;
    let client = collect::client().unwrap_or_else(|error| {
        eprintln!("Client measurements unavailable: {error}");
        "Client measurements and job durations unavailable. See the run.".to_owned()
    });
    let stages = join::read(options)?;
    let base = stages
        .iter()
        .filter_map(|(_, o)| o.as_ref())
        .find_map(|o| o.base.as_deref())
        .unwrap_or(&head);
    let prs = if base != head && base.len() == 40 && base.bytes().all(|c| c.is_ascii_hexdigit()) {
        git(
            root,
            &[
                "log",
                "--first-parent",
                "--format=%s",
                &format!("{base}..{head}"),
            ],
        )
        .unwrap_or_default()
        .lines()
        .filter_map(merged)
        .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let sections = parts(&Stages::read(root)?, &stages);
    let views: Vec<_> = sections
        .iter()
        .map(|(name, section)| (name.as_str(), section.as_str()))
        .collect();
    let file = root.join("reports/dev-range.json");
    let mut history = cost_range::history(&file, &head);
    let range = cost_range::head(&views, &history);
    let mut text = body(
        Batch {
            repo: &repo,
            id,
            base,
            head: &head,
            prs: &prs,
        },
        &views,
        &range,
        &client,
    );
    if std::env::var("GITHUB_EVENT_NAME")? == "push" {
        history.insert(0, text.clone());
        history.truncate(36);
        fs::write(file, serde_json::to_vec(&history)?)?;
    }
    text.push_str(&annotations(root, &repo, &prs));
    use std::io::Write;
    fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(std::env::var("GITHUB_STEP_SUMMARY")?)?
        .write_all(text.as_bytes())?;
    Ok(())
}
