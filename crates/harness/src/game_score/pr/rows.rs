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

pub(super) fn table(diff: &ScenarioDiff, verdicts: &Verdicts) -> String {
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
        if (staged && VILLAGE.iter().any(|prefix| path.starts_with(prefix)))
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

/// What part of the window was counted, if any.
pub(super) fn counted_note(branch: Option<&serde_json::Value>) -> String {
    let Some(report) = branch else {
        return "instructions: not counted (this branch left no report)".to_owned();
    };
    let Some(first) = report["scenarios"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|scenario| scenario["windows"].as_array().into_iter().flatten())
        .map(|w| &w["cost"]["counted"])
        .find(|c| c.is_object())
    else {
        return "instructions: not counted (no Valgrind where this ran, or the counted play failed: its log says why)".to_owned();
    };
    let slice = first["slice_ticks"].as_u64().unwrap_or(0);
    let over = first["over_ticks"].as_u64().unwrap_or(slice);
    format!(
        "instructions: Callgrind counts {slice} ticks spread over the first {over} of each window at one worker"
    )
}
