//! The frame every page shares: the report's style and pointer script
//! (`ci_report/shell.html`), a title, and the navigation between pages.
use crate::ci_report::{
    chart::{self, Axis, Chart, Line},
    format::escape,
};
use crate::site::Site;
use std::fmt::Write;

/// The page of `site/unseen`, linked and written once it has a measurement.
pub(crate) const UNSEEN: &str = "unseen.html";

/// Page file, navigation label.
pub(crate) const NAV: [(&str, &str); 11] = [
    ("index.html", "Today"),
    ("stage-early.html", "Early stage"),
    ("stage-middle.html", "Middle stage"),
    ("stage-late.html", "Late stage"),
    ("cost.html", "Cost by part"),
    ("browser.html", "Browser"),
    ("ci.html", "CI health"),
    ("delivery.html", "Delivery"),
    ("contributors.html", "Contributors"),
    (UNSEEN, "Unseen land"),
    (super::super::tournament::NAME, "AI tournament"),
];

const SHELL: &str = include_str!("../../ci_report/shell.html");

const STYLE: &str = r#"<style>
nav.site { display: flex; flex-wrap: wrap; gap: 6px; }
nav.site a { padding: 2px 10px; border: 1px solid var(--line); border-radius: 999px; text-decoration: none; font-size: 13px; }
nav.site a[aria-current] { background: var(--panel); font-weight: 600; }
.good { color: var(--ok); } .bad { color: var(--bad); }
.cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 360px), 1fr)); gap: 24px; }
.cards h3 { margin: 0; font-size: 14px; }
</style>
</head>"#;

/// The links between the pages, `file` being the current one.
pub(crate) fn nav(file: &str, site: &Site) -> String {
    let mut nav = String::from(r#"<nav class="site" aria-label="Pages">"#);
    for (href, label) in NAV {
        if href == UNSEEN && site.unseen.is_empty() {
            continue;
        }
        let current = if href == file {
            r#" aria-current="page""#
        } else {
            ""
        };
        let _ = write!(nav, r#"<a href="{href}"{current}>{label}</a>"#);
    }
    nav.push_str("</nav>");
    nav
}

/// A whole page: `body` under the title and the navigation.
pub(crate) fn page(file: &str, title: &str, site: &Site, body: &str) -> String {
    let nav = nav(file, site);
    let head = format!(
        r#"<header><h1>{}</h1>{nav}<p class="note">AoeWorld, built by coding agents. Data collected from CI on <code>dev</code>; built {}.</p></header>"#,
        escape(title),
        escape(&site.generated_at)
    );
    SHELL
        .replace(
            "<title>AoeWorld CI report</title>",
            &format!("<title>{} · AoeWorld</title>", escape(title)),
        )
        .replace("</head>", STYLE)
        .replace("{{BODY}}", &format!("{head}{body}"))
}

pub(crate) fn section(html: &mut String, id: &str, title: &str, note: &str, inner: &str) {
    let _ = write!(html, r#"<section id="{id}"><h2>{}</h2>"#, escape(title));
    if !note.is_empty() {
        let _ = write!(html, r#"<p class="note">{}</p>"#, escape(note));
    }
    html.push_str(inner);
    html.push_str("</section>");
}

/// One point of a series: ISO time, stretch (a new stretch breaks the line), value, tip.
pub(crate) struct Point {
    pub(crate) at: String,
    pub(crate) stretch: usize,
    pub(crate) value: f64,
    pub(crate) tip: String,
}

fn seconds(at: &str) -> f64 {
    crate::perf_comment::epoch_seconds(at).unwrap_or(0) as f64
}

/// A chart of named series, each broken where its stretch changes.
pub(crate) fn chart(
    id: &str,
    about: &str,
    axis: Axis,
    series: Vec<(String, Vec<Point>)>,
) -> String {
    let mut tips = Vec::new();
    let lines = series
        .into_iter()
        .map(|(label, points)| {
            let mut segments: Vec<Vec<(f64, f64)>> = Vec::new();
            let mut current = None;
            for point in points {
                let x = seconds(&point.at);
                if current != Some(point.stretch) || segments.is_empty() {
                    segments.push(Vec::new());
                    current = Some(point.stretch);
                }
                if let Some(segment) = segments.last_mut() {
                    segment.push((x, point.value));
                }
                tips.push((x, point.tip));
            }
            Line { label, segments }
        })
        .collect();
    tips.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Series measured at the same moment share one tip.
    let mut merged: Vec<(f64, String)> = Vec::new();
    for (x, text) in tips {
        match merged.last_mut() {
            Some(last) if last.0 == x => {
                last.1.push('\n');
                last.1.push_str(&text);
            }
            _ => merged.push((x, text)),
        }
    }
    let tips = merged;
    chart::render(&Chart {
        id: id.to_owned(),
        about: about.to_owned(),
        axis,
        step: false,
        lines,
        marks: vec![],
        guides: vec![],
        tips,
    })
}

/// A table from a header and rows of cells already escaped; `numeric` marks right-aligned columns.
pub(crate) fn table(head: &[&str], numeric: &[bool], rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return r#"<p class="empty">No data yet.</p>"#.to_owned();
    }
    let class = |i: usize| {
        if numeric.get(i).copied().unwrap_or(false) {
            r#" class="n""#
        } else {
            ""
        }
    };
    let mut html = String::from(r#"<div class="scroll"><table><thead><tr>"#);
    for (i, cell) in head.iter().enumerate() {
        let _ = write!(html, "<th{}>{}</th>", class(i), escape(cell));
    }
    html.push_str("</tr></thead><tbody>");
    for row in rows {
        html.push_str("<tr>");
        for (i, cell) in row.iter().enumerate() {
            let _ = write!(html, "<td{}>{cell}</td>", class(i));
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table></div>");
    html
}

/// A value as the first page showed it: per mille as a percent, large values
/// with an SI suffix, integers grouped, others with two decimals.
pub(crate) fn show(value: Option<f64>, path: &str) -> String {
    let Some(v) = value else { return "—".into() };
    if path.ends_with("_permille") {
        return format!("{:.1}%", v / 10.0);
    }
    if v.abs() >= 10_000.0 {
        return crate::ci_report::format::si(v).replace('G', "B");
    }
    if v.fract() == 0.0 {
        let sign = if v < 0.0 { "−" } else { "" };
        return format!(
            "{sign}{}",
            crate::ci_report::format::grouped(v.abs() as u64)
        );
    }
    if v.abs() >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{}", (v * 100.0).round() / 100.0)
    }
}

/// A change in percent with its tone class, or a dash.
pub(crate) fn change_cell(change: Option<f64>, tone: &str) -> String {
    change.map_or_else(
        || "—".to_owned(),
        |c| {
            format!(
                r#"<span class="{tone}">{}</span>"#,
                crate::ci_report::format::signed(c)
            )
        },
    )
}
