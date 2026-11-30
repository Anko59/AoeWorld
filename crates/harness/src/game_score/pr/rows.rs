//! The table of one scenario in the game section: every row of `gates/benchmark/rows.json` that
//! its windows hold, in the file's order (costs first), one column per window. A cell holds the
//! merge base's value then this branch's (`dev → PR`), one value when both are the same, and is
//! bold when the move is beyond the row's usual spread (`verdict::Beyond`).
use super::{
    compare::{Row, ScenarioDiff, Status, VILLAGE},
    numbers,
    verdict::Verdicts,
};
use std::collections::{BTreeMap, BTreeSet};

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
    for known in numbers::known() {
        let path = known.path.as_str();
        if (!wall && path.starts_with("cost."))
            || (staged && VILLAGE.iter().any(|prefix| path.starts_with(prefix)))
            || windows.iter().all(|rows| !rows.contains_key(path))
        {
            continue;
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
    }
    out
}
