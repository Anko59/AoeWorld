//! The three stage pages, and the tables of the owner's first metrics page.
use super::layout::{change_cell, show, table};
use crate::ci_report::format::escape;
use crate::site::{
    Site,
    game::{self, STAGES, number, text},
    look::{Graph, Run, SCALE_NOTE, Sheet, settings},
    plain::{IMPORTANT, THEMES, per_unit, plain},
    store::Row,
};
use std::fmt::Write;

fn day(at: &str) -> &str {
    at.get(..10).unwrap_or(at)
}

pub(crate) fn places_list(site: &Site) -> String {
    let mut html = String::from(r#"<ul class="events">"#);
    for s in &site.stretches {
        let units = s
            .units
            .map(|u| u.map_or("—".to_owned(), |u| show(Some(u as f64), "")));
        let _ = write!(
            html,
            "<li><b>{}</b> {} (map <code>{}</code>), {} to {}, {} commits; units early {}, middle {}, late {}</li>",
            s.list,
            escape(&s.place),
            escape(&s.map),
            day(&s.from),
            day(&s.to),
            s.commits,
            units[0],
            units[1],
            units[2]
        );
    }
    html.push_str("</ul>");
    html
}

/// The key rows on the three stages: latest value and like-for-like change.
pub(crate) fn scoreboard(site: &Site) -> String {
    let rows: Vec<Vec<String>> = site
        .tracked
        .iter()
        .filter(|t| t.key)
        .map(|t| {
            let mut cells = vec![escape(&t.label)];
            for stage in STAGES {
                let c = game::change(&site.stage_rows, stage, &t.path);
                cells.push(show(c.as_ref().map(|c| c.latest), &t.path));
                let change = c.and_then(|c| c.change);
                cells.push(change_cell(change, game::tone(change, t.better.as_deref())));
            }
            cells
        })
        .collect();
    let mut html = String::new();
    for stage in STAGES {
        if let Some(row) = site
            .stage_rows
            .iter()
            .rev()
            .find(|r| text(r, "stage") == stage && !text(r, "drops").is_empty())
        {
            let _ = write!(
                html,
                "<p>Latest drop beyond the usual spread on <code>{}</code> · {}</p>",
                escape(text(row, "sha")),
                escape(text(row, "drops"))
            );
        }
    }
    html.push_str(&table(
        &[
            "Metric", "Early", "Change", "Middle", "Change", "Late", "Change",
        ],
        &[false, true, true, true, true, true, true],
        &rows,
    ));
    html
}

const STAGES_AT: [&str; 3] = ["30 min", "2 hours", "6 hours"];

/// The games as the charts share them.
pub(crate) fn runs(rows: &[&Row]) -> Vec<Run> {
    rows.iter()
        .map(|r| Run {
            at: text(r, "when").to_owned(),
            place: number(r, "list").and_then(|list| (list as usize).checked_sub(1)),
            sha: text(r, "sha").to_owned(),
            units: number(r, "size.units"),
            start: text(r, "start").to_owned(),
            way: game::way(r),
            note: text(r, "drops").to_owned(),
        })
        .collect()
}

/// One stage page: the important rows large, the others folded by theme, then
/// those that never moved and those without history on this stage.
pub(crate) fn stage(site: &Site, index: usize, sheet: &mut Sheet) -> String {
    let stage = STAGES[index];
    let tick = STAGES_AT[index];
    let rows: Vec<&Row> = site
        .stage_rows
        .iter()
        .filter(|r| text(r, "stage") == stage)
        .collect();
    sheet.runs(stage, runs(&rows));
    let mut large = vec![String::new(); IMPORTANT];
    let mut themes = vec![(0, String::new()); THEMES.len()];
    let (mut still, mut missing, mut inside) = (Vec::new(), Vec::new(), Vec::new());
    for t in &site.tracked {
        let words = plain(t);
        let values: Vec<Option<f64>> = rows.iter().map(|r| number(r, &t.path)).collect();
        let mut known = values.iter().flatten();
        let Some(first) = known.next() else {
            missing.push(vec![
                escape(&words.name),
                escape(&t.label),
                escape(game::measured(false, &t.path)),
            ]);
            continue;
        };
        let change = game::change(&site.stage_rows, stage, &t.path).and_then(|c| c.change);
        inside.push(vec![
            escape(&words.name),
            escape(&t.label),
            change_cell(change, game::tone(change, t.better.as_deref())),
        ]);
        if words.important.is_none() && known.all(|v| v == first) {
            still.push(vec![
                escape(&words.name),
                escape(&t.label),
                escape(THEMES[words.theme]),
                show(Some(*first), &t.path),
            ]);
            continue;
        }
        let html = sheet.figure(Graph {
            id: format!("{stage}-{}", t.path.replace('.', "-")),
            name: &words.name,
            technical: &t.label,
            unit: words.unit,
            better: t.better.as_deref(),
            runs: stage,
            lines: vec![(words.name.clone(), values)],
            share: t.path.ends_with("_permille"),
            per_unit: per_unit(&t.path),
            // How many units live follows the place, not our work.
            quiet: t.path == "size.units",
            counted: game::counted(&t.path),
        });
        if let Some(at) = words.important {
            large[at] = html;
        } else {
            themes[words.theme].0 += 1;
            themes[words.theme].1.push_str(&html);
        }
    }
    let mut html = format!(
        r#"{}{}<details class="fold"><summary>How the charts compare games</summary><p class="note">{SCALE_NOTE}</p></details><section><div class="graphs large">{}</div></section><section><h2>More by theme</h2><input type="search" placeholder="Find a metric" aria-label="Find a metric"><div>"#,
        super::snapshot::stage(rows.last().copied(), tick),
        settings(true),
        large.concat(),
    );
    for (name, (count, charts)) in THEMES.iter().zip(themes) {
        if count > 0 {
            let _ = write!(
                html,
                r#"<details class="theme"><summary>{name}<small>{count}</small></summary><div class="graphs">{charts}</div></details>"#
            );
        }
    }
    for (title, count, table) in [
        (
            "Unchanged since the first game",
            still.len(),
            table(
                &["Metric", "In the code", "Theme", "Value"],
                &[false, false, false, true],
                &still,
            ),
        ),
        (
            "Change across visits",
            inside.len(),
            table(
                &["Metric", "In the code", "Change"],
                &[false, false, true],
                &inside,
            ),
        ),
        (
            "Tracked, not measured on this stage yet",
            missing.len(),
            table(
                &["Metric", "In the code", "Measured"],
                &[false, false, false],
                &missing,
            ),
        ),
    ] {
        let _ = write!(
            html,
            r#"<details class="theme"><summary>{title}<small>{count}</small></summary>{table}</details>"#
        );
    }
    html.push_str("</div></section>");
    html
}
