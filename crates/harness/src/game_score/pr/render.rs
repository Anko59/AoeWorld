//! The game section of the performance comment and the terminal text: the same tables, in Markdown
//! between the two markers of `perf_comment::blocks`, in aligned plain text for the agent.
use super::{
    compare::{Direction, ScenarioDiff, Status, WindowDiff},
    numbers,
    verdict::{self, Beyond, Verdicts},
};
use crate::perf_comment::blocks::{GAME_BEGIN as MARKER, GAME_END};
use serde_json::Value;

/// The characters the block may take of the comment: GitHub refuses 65,536, and the performance
/// numbers share the comment.
const SECTION_LIMIT: usize = 40_000;

/// Where one side's numbers came from, and what that cost.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Source {
    /// An entry of the results cache.
    Cached {
        key: String,
        age_seconds: u64,
        revision: String,
        /// What producing the entry cost when it was made.
        play_seconds: f64,
        /// What finding it cost now.
        lookup_seconds: f64,
    },
    Played {
        build_seconds: f64,
        play_seconds: f64,
        key: Option<String>,
    },
    Unavailable(String),
}

impl Source {
    /// One line about this side. `miss`: a played result is a miss of the results cache (the
    /// merge base's), and building it is part of what the miss cost.
    fn line(&self, what: &str, miss: bool) -> String {
        match self {
            Source::Cached {
                key,
                age_seconds,
                revision,
                play_seconds,
                lookup_seconds,
            } => format!(
                "{what}: cache hit in {lookup_seconds:.1} s (entry {}, made from {} {} ago; it \
                 took {play_seconds:.0} s to play)",
                &key[..12.min(key.len())],
                &revision[..12.min(revision.len())],
                age(*age_seconds)
            ),
            Source::Played {
                build_seconds,
                play_seconds,
                key,
            } => format!(
                "{what}: {}{}played in {play_seconds:.0} s{}",
                if miss { "cache miss, " } else { "" },
                if *build_seconds > 0.0 {
                    format!("built in {build_seconds:.0} s, ")
                } else {
                    String::new()
                },
                key.as_deref().map_or(String::new(), |key| format!(
                    ", stored as entry {}",
                    &key[..12.min(key.len())]
                ))
            ),
            Source::Unavailable(why) => format!("{what}: not available ({why})"),
        }
    }
}

fn age(seconds: u64) -> String {
    match seconds {
        0..=119 => format!("{seconds} s"),
        120..=7199 => format!("{} min", seconds / 60),
        _ => format!("{} h", seconds / 3600),
    }
}

pub(super) struct Page<'a> {
    pub head: &'a str,
    pub base: Option<&'a str>,
    pub map_hash: &'a str,
    /// A link to the CI run that played this, for the section's first line.
    pub run_link: Option<&'a str>,
    pub branch: Option<&'a Value>,
    pub diffs: &'a [ScenarioDiff],
    pub verdicts: &'a Verdicts,
    /// Things worth a line that no number says (an uncommitted tree, a result not stored).
    pub notes: &'a [String],
    pub branch_source: &'a Source,
    pub base_source: &'a Source,
}

struct Table {
    header: Vec<&'static str>,
    rows: Vec<Vec<String>>,
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}

impl Table {
    fn markdown(&self) -> String {
        let mut out = format!(
            "| {} |\n|{}\n",
            self.header.join(" | "),
            "---|".repeat(self.header.len())
        );
        for row in &self.rows {
            let cells: Vec<String> = row.iter().map(|text| cell(text)).collect();
            out.push_str(&format!("| {} |\n", cells.join(" | ")));
        }
        out
    }

    /// Aligned columns; the three last (numbers) to the right.
    fn text(&self) -> String {
        let columns = self.header.len();
        let width = |index: usize| {
            self.rows
                .iter()
                .map(|row| row[index].chars().count())
                .chain([self.header[index].chars().count()])
                .max()
                .unwrap_or(0)
        };
        let widths: Vec<usize> = (0..columns).map(width).collect();
        let line = |cells: Vec<&str>| {
            let parts: Vec<String> = cells
                .iter()
                .enumerate()
                .map(|(index, text)| {
                    if index + 3 >= columns {
                        format!("{text:>width$}", width = widths[index])
                    } else {
                        format!("{text:<width$}", width = widths[index])
                    }
                })
                .collect();
            format!("  {}\n", parts.join("  ").trim_end())
        };
        let mut out = line(self.header.clone());
        for row in &self.rows {
            out.push_str(&line(row.iter().map(String::as_str).collect()));
        }
        out
    }
}

/// The rows of the numbers that changed: those the table names (`named` true), the others
/// (`named` false), or all of them (`None`).
fn changed_table(diff: &ScenarioDiff, named: Option<bool>) -> Table {
    let mut rows = Vec::new();
    for window in &diff.windows {
        for row in &window.changed {
            if named.is_some_and(|named| named != numbers::find(&row.path).is_some()) {
                continue;
            }
            // With nothing to compare with, the merge base's column is empty, not "none".
            let base = if diff.status == Status::Compared {
                numbers::show(&row.path, row.base)
            } else {
                "-".to_owned()
            };
            rows.push(vec![
                window.id.clone(),
                row.label(),
                base,
                numbers::show(&row.path, row.branch),
                verdict::change(row),
            ]);
        }
    }
    Table {
        header: vec!["window", "number", "merge base", "this branch", "change"],
        rows,
    }
}

fn noisy_label(path: &str) -> String {
    match path {
        "cost.tick_seconds" => "seconds inside the ticks".to_owned(),
        "cost.tick_ms.p95" => "tick p95 (ms)".to_owned(),
        "cost.peak_memory_mib" => "peak memory (MiB)".to_owned(),
        "cost.instructions" => "instructions".to_owned(),
        other => numbers::label(other),
    }
}

fn noisy_table(diff: &ScenarioDiff) -> Table {
    let mut rows = Vec::new();
    for window in &diff.windows {
        for row in &window.noisy {
            let change = row
                .percent()
                .map_or_else(|| "-".to_owned(), |percent| format!("{percent:+.0}%"));
            let show = |value: Option<f64>| {
                value.map_or("-".to_owned(), |v| {
                    if v.fract() == 0.0 {
                        format!("{v:.0}")
                    } else {
                        format!("{v:.1}")
                    }
                })
            };
            rows.push(vec![
                window.id.clone(),
                noisy_label(&row.path),
                show(row.base),
                show(row.branch),
                change,
            ]);
        }
    }
    Table {
        header: vec!["window", "cost", "merge base", "this branch", "change"],
        rows,
    }
}

fn unchanged_line(diff: &ScenarioDiff) -> String {
    let total: usize = diff.windows.iter().map(|window| window.unchanged).sum();
    let parts: Vec<String> = diff
        .windows
        .iter()
        .map(|window: &WindowDiff| format!("{} {}", window.id, window.unchanged))
        .collect();
    match diff.status {
        Status::Compared if diff.windows.iter().all(|w| w.changed.is_empty()) => format!(
            "no number changed: this branch plays the same game as the merge base ({total} numbers unchanged: {})",
            parts.join(", ")
        ),
        Status::Compared => format!("{total} numbers unchanged ({}).", parts.join(", ")),
        _ => String::new(),
    }
}

fn scenario_heading(diff: &ScenarioDiff, branch: Option<&Value>) -> String {
    let detail = branch
        .and_then(|report| {
            report["scenarios"]
                .as_array()?
                .iter()
                .find(|scenario| scenario["id"] == diff.id.as_str())
        })
        .map(|scenario| format!(", {} seats, {} ticks", scenario["seats"], scenario["ticks"]))
        .unwrap_or_default();
    format!("{}{detail}", diff.id)
}

fn timing_lines(page: &Page<'_>) -> Vec<String> {
    vec![
        page.base_source.line("merge base", true),
        page.branch_source.line("this branch", false),
    ]
}

fn short(sha: &str) -> &str {
    &sha[..12.min(sha.len())]
}

fn title(page: &Page<'_>) -> String {
    let map = &page.map_hash[..8.min(page.map_hash.len())];
    match page.base {
        Some(base) => format!(
            "merge base {} against this branch {} on map {map}",
            short(base),
            short(page.head)
        ),
        None => format!(
            "this branch {} on map {map}, with nothing to compare with",
            short(page.head)
        ),
    }
}

/// The text the agent reads in the terminal.
pub(super) fn terminal(page: &Page<'_>) -> String {
    let mut out = format!(
        "game score (informational, nothing is gated): {}\n\n",
        title(page)
    );
    for line in &page.verdicts.lines {
        out.push_str(&format!("  {}\n", line.replace("**", "")));
    }
    for note in page.notes {
        out.push_str(&format!("  note: {note}\n"));
    }
    for diff in page.diffs {
        out.push_str(&format!("\n{}\n", scenario_heading(diff, page.branch)));
        if let Status::NoBase(why) | Status::NotComparable(why) = &diff.status {
            out.push_str(&format!("  not compared ({why}); this branch alone:\n"));
        }
        let changed = changed_table(diff, None);
        if !changed.rows.is_empty() {
            out.push_str(&changed.text());
        }
        let unchanged = unchanged_line(diff);
        if !unchanged.is_empty() {
            out.push_str(&format!("  {unchanged}\n"));
        }
        let noisy = noisy_table(diff);
        if !noisy.rows.is_empty() {
            out.push_str("  wall time and memory (noisy, never judged):\n");
            out.push_str(&noisy.text());
        }
    }
    out.push('\n');
    for line in timing_lines(page) {
        out.push_str(&format!("{line}\n"));
    }
    out
}

/// How much of the full table the section keeps: the comment is limited to 65,536 characters and
/// shares them with the performance numbers.
#[derive(Clone, Copy, PartialEq)]
enum Fold {
    Everything,
    WithoutCosts,
    Nothing,
}

/// The tables of every scenario: the numbers that moved (the long tail folded), how many did not,
/// and wall time and memory.
fn full_table(page: &Page<'_>, fold: Fold) -> String {
    let mut out = String::new();
    for diff in page.diffs {
        out.push_str(&format!(
            "\n#### {}\n\n",
            scenario_heading(diff, page.branch)
        ));
        if let Status::NoBase(why) | Status::NotComparable(why) = &diff.status {
            out.push_str(&format!(
                "Not compared ({why}); the numbers of this branch alone:\n\n"
            ));
        }
        let named = changed_table(diff, Some(true));
        if !named.rows.is_empty() {
            out.push_str(&named.markdown());
            out.push('\n');
        }
        // The long tail of a game that went another way stays one click away.
        let rest = changed_table(diff, Some(false));
        if !rest.rows.is_empty() {
            out.push_str(&format!(
                "<details><summary>{} more number{} changed (work per issuer, deliveries by resource, samples)</summary>\n\n{}\n</details>\n\n",
                rest.rows.len(),
                if rest.rows.len() == 1 { "" } else { "s" },
                rest.markdown()
            ));
        }
        let unchanged = unchanged_line(diff);
        if !unchanged.is_empty() {
            out.push_str(&format!("{unchanged}\n\n"));
        }
        let noisy = noisy_table(diff);
        if fold == Fold::Everything && !noisy.rows.is_empty() {
            out.push_str(
                "<details><summary>Wall time and memory (noisy, never judged)</summary>\n\n",
            );
            out.push_str(&noisy.markdown());
            out.push_str("\n</details>\n");
        }
    }
    out
}

/// The numbers that moved beyond their usual spread, worse ones first.
fn beyond_table(verdicts: &Verdicts) -> Table {
    let mut moves: Vec<&Beyond> = verdicts.beyond.iter().collect();
    moves.sort_by_key(|row| row.direction != Direction::Worse);
    let rows = moves
        .into_iter()
        .map(|row| {
            let what = match (row.direction, &row.explanation) {
                (Direction::Worse, Some(why)) => format!("worse, {why}"),
                (Direction::Worse, None) => "worse".to_owned(),
                (_, Some(why)) => format!("better, {why}"),
                (_, None) => "better".to_owned(),
            };
            vec![
                format!("{}/{}", row.scenario, row.window),
                row.number.clone(),
                row.base.clone(),
                row.branch.clone(),
                row.change.clone(),
                what,
            ]
        })
        .collect();
    Table {
        header: vec![
            "scenario/window",
            "number",
            "merge base",
            "this branch",
            "change",
            "",
        ],
        rows,
    }
}

fn body(page: &Page<'_>, fold: Fold) -> String {
    let job = page.run_link.map_or_else(String::new, |link| {
        format!("The `game-score` job of {link}: ")
    });
    let mut out = format!(
        "{MARKER}\n### Game score (informational)\n\n{job}{}. Nothing here gates the pull request: the \
         job fails only when the game crashes or when two runs of one game differ.\n\n**Verdict**\n\n",
        title(page)
    );
    for line in page
        .verdicts
        .lines
        .iter()
        .filter(|line| !page.verdicts.moves.contains(line))
    {
        out.push_str(&format!("- {line}\n"));
    }
    for note in page.notes {
        out.push_str(&format!("- note: {note}\n"));
    }
    let beyond = beyond_table(page.verdicts);
    if !beyond.rows.is_empty() {
        out.push_str("\n**Moved beyond their usual spread**\n\n");
        out.push_str(&beyond.markdown());
    }
    if fold == Fold::Nothing {
        out.push_str(
            "\nThe full table is too long for a comment: `make game-score-pr` prints it.\n",
        );
    } else {
        out.push_str(&format!(
            "\n<details><summary>Full table: every scenario, every number that moved</summary>\n{}\n</details>\n",
            full_table(page, fold)
        ));
    }
    out.push_str("\n**How long it took**\n\n");
    for line in timing_lines(page) {
        out.push_str(&format!("- {line}\n"));
    }
    out.push_str(GAME_END);
    out.push('\n');
    out
}

/// The block of the performance comment: the marker, the verdict, the numbers that moved beyond
/// their usual spread, the full table folded, what it cost, and the closing marker. The table loses
/// its wall times, then itself, when the block would be too long.
pub(super) fn section(page: &Page<'_>) -> String {
    for fold in [Fold::Everything, Fold::WithoutCosts] {
        let text = body(page, fold);
        if text.chars().count() <= SECTION_LIMIT {
            return text;
        }
    }
    body(page, Fold::Nothing)
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;
