//! The table of one scenario in the game section: every row of `gates/benchmark/rows.json` that
//! its windows hold, in the file's order (costs first), one column per window. A cell holds the
//! merge base's value then this branch's (`dev → PR`), one value when both are the same, and is
//! bold when the move is beyond the row's usual spread (`verdict::Beyond`).
use super::{
    compare::{Row, ScenarioDiff, Status, VILLAGE},
    numbers,
    verdict::{Verdicts, is_efficiency},
};
use std::collections::{BTreeMap, BTreeSet};

/// The label above the wall-time and memory rows.
pub(super) const TIMINGS: &str =
    "Runner timings: wall time and memory on shared CI runners, not comparable between runs";

/// The row whose total does not tell a change's cost once the game differs, and what the table says
/// under it then (#2911: one change moved the late total by +6.7%, then by -8.6% one base later).
const TOTAL: &str = "cost.counted.per_tick";
pub(super) const OTHER_GAME: &str = "This change plays another game than the merge base: the total \
     of one game does not show what the change costs";

/// Where the rows come from and how to add one, for the section's last line.
pub(super) const RECIPE: &str =
    "https://github.com/Anko59/AoeWorld/blob/dev/docs/scale/benchmark-rows.md";

fn cell(path: &str, row: Option<&Row>, compared: bool, bold: bool) -> String {
    let Some(row) = row else {
        return "-".to_owned();
    };
    let branch = numbers::show(path, row.branch);
    let text = if !compared || row.base == row.branch {
        branch
    } else {
        format!("{} → {branch}", numbers::show(path, row.base))
    };
    if bold { format!("**{text}**") } else { text }
}

/// A staged scenario (one with a choke) has no village: its village numbers are zero and say
/// nothing.
fn staged(windows: &[BTreeMap<&str, &Row>]) -> bool {
    windows
        .iter()
        .any(|rows| rows.keys().any(|path| path.starts_with("choke.")))
}

/// `wall`: the cost rows are shown (they are the first to go when the comment is too long).
pub(super) fn table(diff: &ScenarioDiff, verdicts: &Verdicts, wall: bool) -> String {
    let compared = diff.status == Status::Compared;
    let windows: Vec<BTreeMap<&str, &Row>> = diff
        .windows
        .iter()
        .map(|window| {
            window
                .changed
                .iter()
                .chain(&window.same)
                .chain(&window.one_sided)
                .chain(&window.noisy)
                .map(|row| (row.path.as_str(), row))
                .collect()
        })
        .collect();
    let bold: BTreeSet<(&str, &str)> = verdicts
        .beyond
        .iter()
        .filter(|beyond| beyond.scenario == diff.id)
        .map(|beyond| (beyond.window.as_str(), beyond.path.as_str()))
        .collect();
    let staged = staged(&windows);
    let mut out = format!(
        "| number | {} |\n|---|{}\n",
        diff.windows
            .iter()
            .map(|window| window.id.as_str())
            .collect::<Vec<_>>()
            .join(" | "),
        "---|".repeat(diff.windows.len())
    );
    let other_game = compared
        && diff
            .windows
            .iter()
            .flat_map(|window| &window.changed)
            .any(|row| !is_efficiency(row));
    let mut timings = false;
    for known in numbers::known() {
        let path = known.path.as_str();
        if (!wall && known.kind == numbers::Kind::Timing)
            || (staged && VILLAGE.iter().any(|prefix| path.starts_with(prefix)))
            || windows.iter().all(|rows| !rows.contains_key(path))
        {
            continue;
        }
        if known.kind == numbers::Kind::Timing && !timings {
            timings = true;
            out.push_str(&format!(
                "| *{TIMINGS}* |{}\n",
                " |".repeat(diff.windows.len())
            ));
        }
        let cells: Vec<String> = diff
            .windows
            .iter()
            .zip(&windows)
            .map(|(window, rows)| {
                let bold = bold.contains(&(window.id.as_str(), path));
                cell(path, rows.get(path).copied(), compared, bold)
            })
            .collect();
        out.push_str(&format!(
            "| {} | {} |\n",
            known.label.replace('|', "\\|"),
            cells.join(" | ")
        ));
        if path == TOTAL && other_game {
            out.push_str(&format!(
                "| *{OTHER_GAME}* |{}\n",
                " |".repeat(diff.windows.len())
            ));
        }
    }
    out
}

/// The `cost.counted` blocks of every window of `report`.
fn counted(report: &serde_json::Value) -> Vec<&serde_json::Value> {
    report["scenarios"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|scenario| scenario["windows"].as_array().into_iter().flatten())
        .map(|window| &window["cost"]["counted"])
        .filter(|counted| counted.is_object())
        .collect()
}

/// One line on the instruction rows: the slice they count, and whether a count repeats (a push to
/// `dev` counts twice, so the merge base says it).
pub(super) fn counted_note(
    base: Option<&serde_json::Value>,
    branch: Option<&serde_json::Value>,
) -> String {
    let Some(branch) = branch else {
        return "instructions: not counted (this branch left no report)".to_owned();
    };
    if counted(branch).is_empty() {
        return "instructions: not counted (no Valgrind where this ran, or the counted play \
                failed: its log says why)"
            .to_owned();
    }
    let first = |key: &str| {
        let counted = counted(branch);
        counted.first().and_then(|counted| counted[key].as_u64())
    };
    let slice = first("slice_ticks").unwrap_or(0);
    let over = first("over_ticks").unwrap_or(slice);
    let mut line = format!(
        "instructions: Callgrind counts {slice} ticks spread over the first {over} of each window at \
         one worker, the ticks alone; they are the cost rows that compare"
    );
    let twice: Vec<(u64, u64)> = [Some(branch), base]
        .into_iter()
        .flatten()
        .flat_map(counted)
        .filter_map(|counted| {
            Some((
                counted["instructions"].as_u64()?,
                counted["again"].as_u64()?,
            ))
        })
        .collect();
    if !twice.is_empty() {
        let same = twice.iter().filter(|(a, b)| a == b).count();
        let worst = twice
            .iter()
            .map(|&(a, b)| a.abs_diff(b) as f64 / a.max(1) as f64 * 100.0)
            .fold(0.0, f64::max);
        line.push_str(&format!(
            "; counted twice, {same} of {} windows gave the same count (largest difference {worst:.3}%)",
            twice.len()
        ));
    }
    line
}
