//! The head of the game section (#2941): each stage's instructions per tick against the range of
//! the recent batches and their bases from the same saved position (the stage list of
//! one night, #2996) at the same size. The verdict below it cannot say this: in a different game it
//! judges no cost. Information, never a fault.
//!
//! Dev push summaries carry forward the range even after the PR writer was retired.
//! Counts outside the range do not widen it until they return as the next base.
const POSITION: &str = ", saved position ";
use crate::{game_score::stages::RESIZED, perf_comment::GAME_END};
use std::{fmt::Write as _, path::Path};

/// The pull requests a range is made of, newest first.
const LAST: usize = 12;
/// Fewer counts than this make no range: the position or the size is too new.
const FEW: usize = 4;
/// How far beyond the range a count must lie. Two counts of one game differ by about 0.5 percent,
/// and without this nearly every second pull request would stand out.
const ASIDE: f64 = 0.02;

/// A merge base this many times dearer than the next newer one lies before a big saving. The range
/// starts after it: beside the old level, a stage that lost the saving again would look normal.
const SAVING: f64 = 1.15;

/// Where one stage's part of a comment started from.
#[derive(Debug, PartialEq)]
struct Start {
    map: String,
    /// The first digits of the stage list's hash. `None`: the comment does not name it (written
    /// before #2996), so it is unknown, and unknown is not the same as any other, unknown or not.
    position: Option<String>,
}

impl Start {
    /// Read from the part's first line; `None` when the stage was not played.
    fn read(part: &str) -> Option<Self> {
        let hex =
            |text: &str| -> String { text.chars().take_while(char::is_ascii_hexdigit).collect() };
        let rest = part.split_once(" on map ")?.1;
        let map = hex(rest);
        let position = rest[map.len()..]
            .strip_prefix(POSITION)
            .map(hex)
            .filter(|position| !position.is_empty());
        Some(Self { map, position })
    }

    /// Whether both are known to start from one position; `None` when either is unknown.
    fn same(&self, other: &Self) -> Option<bool> {
        Some(self.position.as_ref()? == other.position.as_ref()?)
    }

    fn name(&self) -> String {
        match &self.position {
            Some(position) => format!("map {}{POSITION}{position}", self.map),
            None => format!("map {}{POSITION}unknown", self.map),
        }
    }
}

/// What one stage's part of a comment says about its cost.
#[derive(Debug, PartialEq)]
struct Costs {
    start: Start,
    /// The row's label, which says which ticks were counted: counts under another do not compare.
    counting: String,
    units: f64,
    /// Instructions per tick of the merge base (absent when it was not counted), then the branch.
    base: Option<f64>,
    branch: f64,
    /// The same by phase, for stages counted on request.
    phases: Vec<(String, Option<f64>, f64)>,
}

/// One earlier pull request at the same stage.
struct Game {
    costs: Costs,
    /// Its own comment says that it stood outside the range.
    outside: bool,
}

/// A cell of the table: `base → branch`, or one value when both are the same.
fn cell(text: &str, compared: bool) -> Option<(Option<f64>, f64)> {
    let number = |text: &str| text.trim().replace([',', '*'], "").parse::<f64>().ok();
    match text.split_once('→') {
        Some((base, branch)) => Some((number(base), number(branch)?)),
        None => number(text).map(|value| (compared.then_some(value), value)),
    }
}

/// The costs in one stage's part; `None` when it was not played or not counted.
fn costs(part: &str) -> Option<Costs> {
    let start = Start::read(part)?;
    let compared = !part.contains("\nNot compared (");
    let (mut total, mut units, mut phases) = (None, None, Vec::new());
    let mut counting = "";
    for line in part.lines().filter(|line| line.starts_with("| ")) {
        let mut cells = line.trim_matches('|').split('|').map(str::trim);
        let (Some(label), Some(value)) = (cells.next(), cells.next()) else {
            continue;
        };
        if label.starts_with("instructions per tick, all threads") {
            (total, counting) = (cell(value, compared), label);
        } else if label == "units alive at the end" {
            units = cell(value, compared);
        } else if let Some(phase) = label.strip_prefix("instructions per tick: ")
            && let Some((base, branch)) = cell(value, compared)
        {
            let name = phase.split(" (").next().unwrap_or(phase);
            phases.push((name.to_owned(), base, branch));
        }
    }
    let (base, branch) = total?;
    Some(Costs {
        start,
        counting: counting.to_owned(),
        units: units?.1,
        base,
        branch,
        phases,
    })
}

/// The hidden mark of a stage that stood outside its range. It ends its line: a line that begins
/// with it is raw HTML to GitHub, which then shows the asterisks of the bold text.
fn mark(stage: &str) -> String {
    format!("<!-- aoe-cost-outside {stage} -->")
}

/// The part of `stage` in a whole comment.
fn part_of<'a>(body: &'a str, stage: &str) -> Option<&'a str> {
    let start = body.find(&format!("\n#### The {stage} stage (game tick"))? + 1;
    let rest = &body[start..];
    let end = [rest.find("\n#### The "), rest.find(GAME_END)];
    Some(&rest[..end.into_iter().flatten().min().unwrap_or(rest.len())])
}

/// The newest pull requests that played `stage` from the position and at the size of `now`, counted
/// the same way, back to the last big saving.
fn past(comments: &[String], stage: &str, now: &Costs) -> Vec<Game> {
    let mut newer = f64::INFINITY;
    comments
        .iter()
        .filter_map(|body| {
            Some(Game {
                costs: costs(part_of(body, stage)?)?,
                outside: body.contains(&mark(stage)),
            })
        })
        .filter(|game| {
            let ratio = game.costs.units / now.units;
            game.costs.start.same(&now.start) == Some(true)
                && game.costs.counting == now.counting
                && ratio.max(1.0 / ratio) < RESIZED
        })
        .take(LAST)
        .take_while(|game| {
            let level = game.costs.base.unwrap_or(newer);
            let same = level <= newer * SAVING;
            newer = level;
            same
        })
        .collect()
}

fn millions(count: f64) -> String {
    format!("{:.1}", count / 1e6)
}

/// Where the cost comes from: the merge base, then the phase that rose most.
fn origin(now: &Costs) -> String {
    let Some(base) = now.base else {
        return "Its merge base was not counted.".to_owned();
    };
    let change = now.branch / base - 1.0;
    let mut text = format!("Its merge base costs {} million", millions(base));
    if change.abs() <= ASIDE {
        text.push_str(": `dev` had moved before this change.");
        return text;
    }
    let _ = write!(text, " ({:+.1}%).", change * 100.0);
    if change < 0.0 {
        return text;
    }
    let most = now
        .phases
        .iter()
        .filter_map(|(name, base, branch)| Some((name, (*base)?, *branch)))
        .max_by(|a, b| (a.2 - a.1).total_cmp(&(b.2 - b.1)));
    let _ = match most {
        Some((name, base, branch)) => write!(
            text,
            " Largest rise by phase: {name}, {} to {} million.",
            millions(base),
            millions(branch)
        ),
        None => write!(text, " The daily run breaks down the cost by phase."),
    };
    text
}

/// Whether the stages start from another position than in the newest earlier comment that played
/// them; empty when all are known to start from the same one, or no earlier comment played them.
fn moved(parts: &[(&str, &str)], comments: &[String]) -> String {
    let (mut changed, mut unknown) = (Vec::new(), Vec::new());
    for &(stage, part) in parts {
        let earlier = comments
            .iter()
            .find_map(|body| Start::read(part_of(body, stage)?));
        let (Some(now), Some(earlier)) = (Start::read(part), earlier) else {
            continue;
        };
        match now.same(&earlier) {
            Some(true) => {}
            Some(false) => changed.push(stage),
            None => unknown.push(stage),
        }
    }
    let mut text = Vec::new();
    if !changed.is_empty() {
        text.push(format!(
            "**The saved position changed** since the newest earlier comment ({}): do not compare with \
             comments that name another position.",
            changed.join(", ")
        ));
    }
    if !unknown.is_empty() {
        text.push(format!(
            "Whether the saved position changed since the newest earlier comment is **unknown** ({}): \
             one of the two does not name its position, so do not compare them.",
            unknown.join(", ")
        ));
    }
    text.join(" ")
}

/// The head: whether the saved position changed, then the stages outside their range, then one line
/// for the others. `parts` are the stages of this run, `comments` the recent performance comments of
/// others, newest first.
pub(crate) fn head(parts: &[(&str, &str)], comments: &[String]) -> String {
    let (mut outside, mut others, mut dearer) = (Vec::new(), Vec::new(), false);
    for &(stage, part) in parts {
        let Some(now) = costs(part) else {
            others.push(format!("{stage} not counted"));
            continue;
        };
        let games = past(comments, stage, &now);
        let counts: Vec<f64> = games
            .iter()
            .flat_map(|game| {
                let branch = (!game.outside).then_some(game.costs.branch);
                [game.costs.base, branch].into_iter().flatten()
            })
            .collect();
        let cost = millions(now.branch);
        if games.len() < FEW || counts.len() < FEW {
            others.push(format!(
                "{stage} {cost} million, too new to compare ({} games on {} at this size, counted \
                 this way, since any big saving)",
                games.len(),
                now.start.name()
            ));
            continue;
        }
        let low = counts.iter().copied().fold(f64::INFINITY, f64::min);
        let high = counts.iter().copied().fold(0.0, f64::max);
        let range = format!("{} to {}", millions(low), millions(high));
        let above = now.branch > high * (1.0 + ASIDE);
        if above || now.branch < low * (1.0 - ASIDE) {
            dearer |= above;
            outside.push(format!(
                "> - **The {stage} stage costs {cost} million instructions per tick, {} its \
                 recent range of {range} million** ({} batches and their bases on \
                 {} at this size). {} {}",
                if above { "above" } else { "below" },
                games.len(),
                now.start.name(),
                origin(&now),
                mark(stage)
            ));
        } else {
            others.push(format!("{stage} {cost} million, inside {range}"));
        }
    }
    let mut text = moved(parts, comments);
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    if !outside.is_empty() {
        let kind = if dearer { "WARNING" } else { "NOTE" };
        let _ = write!(
            text,
            "> [!{kind}]\n> Worth a look, not yet a finding: only a few ticks are counted, and one \
             short burst in them moves the number.\n>\n{}\n\n",
            outside.join("\n")
        );
    }
    if !others.is_empty() {
        let _ = write!(
            text,
            "Instructions per tick against recent batches: {}.",
            others.join("; ")
        );
    }
    text.trim_end().to_owned()
}

/// The rolling history comes only from dev. Never compare a rerun with itself.
pub(crate) fn history(path: &Path, current: &str) -> Vec<String> {
    let mut reports: Vec<String> = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let own = format!("<!-- aoe-dev-batch {current} -->");
    reports.retain(|report| {
        report.contains(crate::perf_comment::GAME_BEGIN) && !report.contains(&own)
    });
    unique_batches(&mut reports);
    reports
}

fn unique_batches(found: &mut Vec<String>) {
    let mut seen = std::collections::BTreeSet::new();
    found.retain(|body| {
        let Some((_, rest)) = body.split_once("<!-- aoe-dev-batch ") else {
            return true;
        };
        seen.insert(rest.lines().next().unwrap_or_default().to_owned())
    });
}

#[cfg(test)]
#[path = "tests/cost_range.rs"]
mod tests;
