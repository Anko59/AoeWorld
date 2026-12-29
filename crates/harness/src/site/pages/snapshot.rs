//! First-screen summaries use absolute values from the latest observation.
//! The scale and period switches apply to the historical charts below them.
use super::layout::show;
use crate::ci_report::format::escape;
use crate::site::{
    game::{number, text},
    store::Row,
};
use std::fmt::Write;

/// A labelled bar on a shared zero-based scale, using two escaped table cells.
pub(super) fn bar(label: &str, value: &str, fraction: f64) -> String {
    format!(
        r#"<li><span>{}</span><b>{}</b><i><i style="width:{:.2}%"></i></i></li>"#,
        label,
        value,
        fraction.clamp(0.0, 1.0) * 100.0
    )
}

pub(super) fn stage(latest: Option<&Row>, tick: &str) -> String {
    let Some(row) = latest else {
        return String::new();
    };
    let mut html = format!(
        r#"<section class="snapshot"><h2>{} · {tick}</h2><dl class="tiles">"#,
        escape(&crate::site::game::display(text(row, "place")))
    );
    for (field, label) in [
        ("size.units", "Units"),
        ("size.villagers", "Villagers"),
        ("size.completed_town_centers", "Town Centers"),
        ("size.buildings", "Buildings"),
    ] {
        if let Some(value) = number(row, field) {
            let _ = write!(
                html,
                "<div><dt>{label}</dt><dd>{}</dd></div>",
                show(Some(value), "")
            );
        }
    }
    html.push_str("</dl>");
    let goods: Vec<_> = [
        ("Food", "food"),
        ("Wood", "wood"),
        ("Gold", "gold"),
        ("Stone", "stone"),
    ]
    .into_iter()
    .filter_map(|(name, key)| Some((name, number(row, &format!("economy.delivered.{key}"))?)))
    .collect();
    let sum: f64 = goods.iter().map(|(_, n)| n).sum();
    if sum > 0.0 {
        html.push_str(
            r#"<h3>Delivered during the test</h3><div class="stack" aria-hidden="true">"#,
        );
        for (_, n) in &goods {
            let _ = write!(html, r#"<i style="width:{:.3}%"></i>"#, n / sum * 100.0);
        }
        html.push_str(r#"</div><ul class="cargo">"#);
        for (name, n) in goods {
            let _ = write!(html, "<li>{name} <b>{}</b></li>", show(Some(n), ""));
        }
        html.push_str("</ul>");
    }
    html + "</section>"
}

pub(super) fn pushes(runs: &[&Row]) -> String {
    let mut result = String::new();
    let mut counts = [0usize; 4];
    for run in runs {
        let i = match text(run, "result") {
            "success" => 0,
            "failure" => 1,
            "cancelled" => 2,
            _ => 3,
        };
        counts[i] += 1;
    }
    let labels = ["Passed", "Failed", "Cancelled", "Other"];
    let mut key = String::new();
    for (i, n) in counts.iter().enumerate() {
        if *n == 0 {
            continue;
        }
        let _ = write!(
            result,
            r#"<i class="ci-{i}" style="width:{:.3}%"></i>"#,
            *n as f64 / runs.len() as f64 * 100.0
        );
        let _ = write!(key, r#"<li class="ci-{i}">{} <b>{n}</b></li>"#, labels[i]);
    }
    format!(
        r#"<section class="snapshot"><h2>{} pushes</h2><div class="stack" aria-hidden="true">{result}</div><ul class="cargo">{key}</ul></section>"#,
        runs.len()
    )
}

/// Reuse the two leading cells of a sorted table (name, count).
pub(super) fn merged(rows: &[(u32, Vec<String>)]) -> String {
    let Some((most, _)) = rows.first() else {
        return String::new();
    };
    let bars: String = rows
        .iter()
        .take(6)
        .map(|(n, cells)| bar(&cells[0], &cells[1], f64::from(*n) / f64::from(*most)))
        .collect();
    format!(
        r#"<section class="snapshot"><h2>Pull requests merged</h2><ul class="bars">{bars}</ul></section>"#
    )
}
