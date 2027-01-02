//! The AI tournament on the public site: `ai.html` and its modules (static,
//! deployed with the other pages) read `results.json` from the `ai-results`
//! branch, which `make ai-dashboard` refreshes from the machine that plays
//! the games (docs/site.md).
mod families;
pub(crate) mod finals;
mod groups;
pub(crate) mod live;
mod observations;
pub(crate) mod publish;
pub(crate) mod read;
mod statistics;
pub(crate) mod summary;
#[cfg(test)]
mod tests;

use super::Result;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The files of the page beside `ai.html`, under `ai/`.
pub(crate) const FILES: [(&str, &str); 22] = [
    ("ai/style.css", include_str!("page/style.css")),
    ("ai/app.js", include_str!("page/app.js")),
    ("ai/history.js", include_str!("page/history.js")),
    ("ai/dom.js", include_str!("page/dom.js")),
    ("ai/charts.js", include_str!("page/charts.js")),
    ("ai/shields.js", include_str!("page/shields.js")),
    ("ai/final.js", include_str!("page/final.js")),
    ("ai/ranking.js", include_str!("page/ranking.js")),
    ("ai/groups.js", include_str!("page/groups.js")),
    ("ai/trends.js", include_str!("page/trends.js")),
    (
        "ai/trends/balance.js",
        include_str!("page/trends/balance.js"),
    ),
    (
        "ai/trends/chapters.js",
        include_str!("page/trends/chapters.js"),
    ),
    ("ai/trends/civs.js", include_str!("page/trends/civs.js")),
    (
        "ai/trends/economy.js",
        include_str!("page/trends/economy.js"),
    ),
    ("ai/trends/parts.js", include_str!("page/trends/parts.js")),
    ("ai/trends/places.js", include_str!("page/trends/places.js")),
    (
        "ai/trends/survival.js",
        include_str!("page/trends/survival.js"),
    ),
    ("ai/trends/units.js", include_str!("page/trends/units.js")),
    ("ai/trends/war.js", include_str!("page/trends/war.js")),
    ("ai/games.js", include_str!("page/games.js")),
    ("ai/profile.js", include_str!("page/profile.js")),
    ("ai/workshop.js", include_str!("page/workshop.js")),
];
const PAGE: &str = include_str!("page/ai.html");
pub(crate) const NAME: &str = "ai.html";

/// With nothing new, the file is still replaced this often, so the page can
/// tell a quiet tournament from a publisher that stopped.
const HEARTBEAT: Duration = Duration::from_secs(20 * 60);

#[derive(clap::Args)]
pub(crate) struct Options {
    /// The tournament's directory (its FORMAT.md; default `AI_RESULTS`).
    #[arg(long)]
    from: Option<PathBuf>,
    /// Write `results.json` here and publish nothing.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Keep publishing, looking for news this often (seconds).
    #[arg(long)]
    every: Option<u64>,
}

/// `ai.html`, with the site's navigation in it.
pub(crate) fn page(nav: &str) -> String {
    PAGE.replace("{{NAV}}", nav)
}

fn results(from: &Path) -> Result<summary::Results> {
    if !from.is_dir() {
        return Err(format!("{}: no such directory", from.display()).into());
    }
    let user = std::env::var("USER").unwrap_or_default();
    let records = read::read(from, &user)?;
    if records.skipped > 0 {
        eprintln!(
            "ai dashboard: {} unreadable file(s) or line(s) skipped",
            records.skipped
        );
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    let now = crate::ci_report::calendar::iso(now);
    Ok(summary::summarise(&records, &now))
}

pub(crate) fn run(options: Options) -> Result<()> {
    let from = super::pick(options.from, "AI_RESULTS", None)?;
    if let Some(out) = options.out {
        fs::write(&out, serde_json::to_string(&results(&from)?)?)?;
        if let Some(statistics) = statistics::build(&from)? {
            fs::write(out.with_file_name(statistics::NAME), statistics)?;
        }
        println!("ai dashboard: {}", out.display());
        return Ok(());
    }
    let mut published: Option<(String, Instant)> = None;
    loop {
        let step = refresh(&from, &mut published);
        let Some(every) = options.every else {
            return step;
        };
        // One failed upload is not the end: the next look tries again.
        if let Err(error) = step {
            eprintln!("ai dashboard: {error}");
        }
        std::thread::sleep(Duration::from_secs(every.max(60)));
    }
}

fn refresh(from: &Path, published: &mut Option<(String, Instant)>) -> Result<()> {
    let mut results = results(from)?;
    let at = std::mem::take(&mut results.published);
    let statistics = statistics::build(from)?;
    let content = serde_json::to_string(&results)? + statistics.as_deref().unwrap_or_default();
    if published
        .as_ref()
        .is_some_and(|(old, when)| *old == content && when.elapsed() < HEARTBEAT)
    {
        return Ok(());
    }
    results.published.clone_from(&at);
    publish::publish(
        &serde_json::to_string(&results)?,
        statistics.as_deref(),
        &at,
    )?;
    println!(
        "ai dashboard: {at}: {} AIs, {} games published",
        results.ais.len(),
        results.games_played
    );
    *published = Some((content, Instant::now()));
    Ok(())
}
