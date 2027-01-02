//! The frame every page shares: the look of `site.css`, a title, and the
//! navigation, a few groups with their pages under them.
use crate::ci_report::format::escape;
use crate::site::{
    Site,
    look::{Graph, Run, Sheet},
};
use std::{collections::BTreeMap, fmt::Write};

/// The page of `site/unseen`, linked and written once it has a measurement.
pub(crate) const UNSEEN: &str = "unseen.html";

/// Page file, navigation label.
pub(crate) const NAV: [(&str, &str); 13] = [
    ("index.html", "Today"),
    (super::super::changes::NAME, "What changed"),
    ("stage-early.html", "Early"),
    ("stage-middle.html", "Middle"),
    ("stage-late.html", "Late"),
    ("cost.html", "Cost"),
    (UNSEEN, "Unseen land"),
    ("browser.html", "Browser"),
    ("ci.html", "CI health"),
    ("delivery.html", "Delivery"),
    ("contributors.html", "Contributors"),
    (super::super::tournament::NAME, "Computer players"),
    (super::super::contest::NAME, "Captains and Generals"),
];

/// The groups of the navigation: label and how many pages of [`NAV`] each holds.
const GROUPS: [(&str, usize); 5] = [
    ("Today", 1),
    ("Changes", 1),
    ("Game", 6),
    ("Work", 3),
    ("Tournament", 2),
];

fn link(href: &str, label: &str, current: bool) -> String {
    let current = if current {
        r#" aria-current="page""#
    } else {
        ""
    };
    format!(r#"<li><a href="{href}"{current}>{label}</a></li>"#)
}

/// The links between the pages, `file` being the current one.
pub(crate) fn nav(file: &str, site: &Site) -> String {
    let (mut groups, mut pages, mut from) = (String::new(), String::new(), 0);
    for (label, count) in GROUPS {
        let mine = &NAV[from..from + count];
        from += count;
        let here = mine.iter().any(|(page, _)| *page == file);
        groups.push_str(&link(mine[0].0, label, here));
        if here && count > 1 {
            pages = mine
                .iter()
                .filter(|(page, _)| *page != UNSEEN || !site.unseen.is_empty())
                .map(|(page, label)| link(page, label, *page == file))
                .collect();
        }
    }
    if !pages.is_empty() {
        pages = format!(r#"<ul class="pages">{pages}</ul>"#);
    }
    format!(r#"<nav class="site" aria-label="Pages"><ul class="groups">{groups}</ul>{pages}</nav>"#)
}

/// A whole page: `body` under the band with the navigation, the title and `lead`.
pub(crate) fn page(file: &str, title: &str, site: &Site, lead: &str, body: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<title>{title} · AoeWorld</title>
<link rel="stylesheet" href="site.css">
<script defer src="site.js"></script>
</head>
<body>
<header class="masthead"><div>
{nav}
<h1>{title}</h1>
{lead}
</div></header>
<main>
{body}
<p class="built">AoeWorld · <code>dev</code> · {built} · Download <a href="data/stage_rows.jsonl">stages</a>, <a href="data/daily_counts.jsonl">daily counts</a>, <a href="data/client_rows.jsonl">browser</a>, <a href="data/ci_runs.jsonl">CI</a>, <a href="data/pulls.jsonl">pull requests</a>.</p>
</main>
</body>
</html>
"#,
        title = escape(title),
        nav = nav(file, site),
        built = escape(&site.generated_at)
    )
}

pub(crate) fn section(html: &mut String, id: &str, title: &str, note: &str, inner: &str) {
    let _ = write!(html, r#"<section id="{id}"><h2>{}</h2>"#, escape(title));
    if !note.is_empty() {
        let _ = write!(html, r#"<p class="note">{}</p>"#, escape(note));
    }
    html.push_str(inner);
    html.push_str("</section>");
}

/// One point of a series: ISO time, value, and more words for its tip.
pub(crate) struct Point {
    pub(crate) at: String,
    pub(crate) value: f64,
    pub(crate) tip: String,
}

/// A chart of named series that share no runs with other charts.
pub(crate) fn chart(
    sheet: &mut Sheet,
    id: &str,
    name: &str,
    note: &str,
    unit: &str,
    better: Option<&str>,
    series: Vec<(String, Vec<Point>)>,
) -> String {
    let mut runs: BTreeMap<&str, String> = BTreeMap::new();
    for point in series.iter().flat_map(|(_, points)| points) {
        let note = runs.entry(&point.at).or_default();
        if !point.tip.is_empty() && !note.contains(&point.tip) {
            let gap = if note.is_empty() { "" } else { "; " };
            let _ = write!(note, "{gap}{}", point.tip);
        }
    }
    let lines = series
        .iter()
        .map(|(label, points)| {
            let mine: BTreeMap<&str, f64> =
                points.iter().map(|p| (p.at.as_str(), p.value)).collect();
            let values = runs.keys().map(|at| mine.get(at).copied()).collect();
            (label.clone(), values)
        })
        .collect();
    let runs = runs
        .into_iter()
        .map(|(at, note)| Run {
            at: at.to_owned(),
            note,
            ..Run::default()
        })
        .collect();
    sheet.runs(id, runs);
    sheet.figure(Graph {
        id: id.to_owned(),
        name,
        technical: note,
        unit,
        better,
        runs: id,
        lines,
        ..Graph::default()
    })
}

/// `24 Dec`, or `24 Dec 15:09` for a time with its hour.
pub(crate) fn moment(at: &str, hour: bool) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let part = |range: std::ops::Range<usize>| at.get(range)?.parse::<usize>().ok();
    let month = part(5..7).and_then(|m| MONTHS.get(m.checked_sub(1)?));
    let (Some(day), Some(month)) = (part(8..10), month) else {
        return escape(at);
    };
    match at.get(11..16).filter(|_| hour) {
        Some(time) => format!("{day} {month} {}", escape(time)),
        None => format!("{day} {month}"),
    }
}

/// The link to a pull request.
pub(crate) fn pull(number: f64) -> String {
    format!(r#"<a href="https://github.com/Anko59/AoeWorld/pull/{number}">#{number}</a>"#)
}

/// A long table or list, folded under its title and count.
pub(crate) fn folded(title: &str, count: usize, inner: &str) -> String {
    format!(
        r#"<details class="theme"><summary>{}<small>{count}</small></summary>{inner}</details>"#,
        escape(title)
    )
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
