//! One Markdown report for the stage log, job summary and PR comment.
use super::{
    compare::{Direction, ScenarioDiff, Status},
    rows,
    verdict::{Beyond, Verdicts},
};
use serde_json::Value;

pub(super) struct Page<'a> {
    pub head: &'a str,
    pub base: Option<&'a str>,
    pub map_hash: &'a str,
    /// The hash of the stage list both sides start from; `None` when the game is no stage.
    pub position: Option<&'a str>,
    /// A link to the CI run that played this, for the section's first line.
    pub run_link: Option<&'a str>,
    pub branch: Option<&'a Value>,
    pub diffs: &'a [ScenarioDiff],
    pub verdicts: &'a Verdicts,
    /// Things worth a line that no number says (an uncommitted tree, a result not stored).
    pub notes: &'a [String],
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

fn short(sha: &str) -> &str {
    &sha[..12.min(sha.len())]
}

fn title(page: &Page<'_>) -> String {
    let digits = |hash: &str| hash[..8.min(hash.len())].to_owned();
    let mut map = digits(page.map_hash);
    if let Some(position) = page.position {
        map = format!("{map}, saved position {}", digits(position));
    }
    match page.base {
        Some(base) => format!(
            "dev before {} against dev after {} on map {map}",
            short(base),
            short(page.head)
        ),
        None => format!(
            "this branch {} on map {map}, with nothing to compare with",
            short(page.head)
        ),
    }
}

fn full_table(page: &Page<'_>) -> String {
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
        out.push_str(&rows::table(diff, page.verdicts));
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
            let what = if row.direction == Direction::Worse {
                "worse"
            } else {
                "better"
            }
            .to_owned();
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
            "dev before",
            "dev after",
            "change",
            "",
        ],
        rows,
    }
}

/// Compare only the two builds that replayed this saved position.
/// History of other PRs can mix positions, builds and game sizes.
pub(super) fn tick_cost(diff: &ScenarioDiff) -> Option<String> {
    if diff.status != Status::Compared {
        return None;
    }
    let costs = &diff.windows.iter().find(|w| w.id == "measure")?.noisy;
    let tick = costs
        .iter()
        .find(|row| row.path == "cost.counted.per_tick")?;
    let (base, branch, change) = (tick.base?, tick.branch?, tick.percent()?);
    let mut line = format!(
        "**Instructions per tick {change:+.1}%** ({:.2}M → {:.2}M).",
        base / 1e6,
        branch / 1e6
    );
    if let Some(per_unit) = costs
        .iter()
        .find(|row| row.path == "cost.counted.per_tick_per_unit")
        .and_then(|row| row.percent())
    {
        line.push_str(&format!(" Per unit alive {per_unit:+.1}%."));
    }
    if diff
        .windows
        .iter()
        .flat_map(|w| &w.changed)
        .any(|r| !super::verdict::is_efficiency(r))
    {
        line.push_str(" Gameplay also changed, so the two runs did different work.");
    }
    if change > 0.0 {
        let rise = costs
            .iter()
            .filter_map(|row| {
                let phase = row.path.strip_prefix("cost.counted.phases.")?;
                let increase = row.branch? - row.base?;
                (increase > 0.0).then_some((phase, increase))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((phase, more)) = rise {
            line.push_str(&format!(
                " Largest increase in {phase} (+{more:.0} instructions per tick)."
            ));
        }
    }
    Some(line)
}

pub(super) fn section(page: &Page<'_>) -> String {
    let job = page.run_link.map_or_else(String::new, |link| {
        format!("The real-map games of {link}: ")
    });
    let mut out = format!(
        "### Real-map games\n\n{job}{}.\n\n**Verdict**\n\n",
        title(page)
    );
    for cost in page.diffs.iter().filter_map(tick_cost) {
        out.push_str(&format!("- {cost}\n"));
    }
    for line in &page.verdicts.lines {
        out.push_str(&format!("- {line}\n"));
    }
    let timing = |note: &&String| {
        note.contains(": built in ")
            || note.contains(": cache hit (")
            || note.contains(": downloaded the reference in ")
    };
    for note in page.notes.iter().filter(|note| !timing(note)) {
        out.push_str(&format!("- note: {note}\n"));
    }
    let beyond = beyond_table(page.verdicts);
    if !beyond.rows.is_empty() {
        out.push_str("\n**Moved beyond their usual spread**\n\n");
        out.push_str(&beyond.markdown());
    }
    out.push_str(&format!(
        "\n**Every row** (dev before → after, one value when equal, **bold** beyond the usual spread)\n{}",
        full_table(page)
    ));
    out.push_str(&format!(
        "\nRows: `gates/benchmark/rows.json`. [Add a row]({}): one counter in the game, one line \
         in the file.\n",
        rows::RECIPE
    ));
    let mut times = page.notes.iter().filter(timing).peekable();
    if times.peek().is_some() {
        out.push_str("\n**How long it took**\n\n");
    }
    for note in times {
        out.push_str(&format!("- {note}\n"));
    }
    out
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;
