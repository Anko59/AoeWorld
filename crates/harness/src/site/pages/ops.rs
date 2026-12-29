//! Cost by part of the tick, the browser numbers and CI health.
use super::layout::{Point, chart, folded, moment, section, show, table};
use crate::ci_report::format::escape;
use crate::site::{
    Site,
    game::{STAGES, display, number, text},
    look::{Graph, Run, Sheet, settings},
    store::Row,
};
use std::collections::BTreeMap;

/// Millions of instructions per tick by part, per stage, from the daily run.
pub(crate) fn cost(site: &Site, sheet: &mut Sheet) -> String {
    let mut html = String::new();
    let mut shares = String::new();
    for stage in STAGES {
        let rows: Vec<_> = site
            .daily
            .iter()
            .filter(|r| text(r, "stage") == stage)
            .collect();
        let Some(latest) = rows.iter().map(|r| text(r, "day")).max() else {
            continue;
        };
        let mut parts: Vec<&str> = rows.iter().map(|r| text(r, "part")).collect();
        parts.sort_unstable();
        parts.dedup();
        let mut days: Vec<&str> = rows.iter().map(|r| text(r, "day")).collect();
        days.sort_unstable();
        days.dedup();
        let shown_days: Vec<&str> = days.iter().rev().take(6).rev().copied().collect();
        let mut head = vec![
            "Part".to_owned(),
            format!("Share on {}", moment(latest, false)),
        ];
        head.extend(shown_days.iter().map(|d| moment(d, false)));
        let mut table_rows: Vec<(f64, Vec<String>)> = parts
            .iter()
            .map(|part| {
                let at = |day: &str| {
                    rows.iter()
                        .find(|r| text(r, "part") == *part && text(r, "day") == day)
                        .copied()
                };
                let share = at(latest).and_then(|r| number(r, "share_pct"));
                let mut cells = vec![
                    escape(part),
                    share.map_or("—".into(), |s| format!("{s:.1}%")),
                ];
                cells.extend(
                    shown_days
                        .iter()
                        .map(|d| show(at(d).and_then(|r| number(r, "millions_per_tick")), "")),
                );
                (share.unwrap_or(-1.0), cells)
            })
            .collect();
        table_rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let numeric: Vec<bool> = (0..head.len()).map(|i| i > 0).collect();
        let whole: Vec<&&Row> = rows
            .iter()
            .filter(|r| text(r, "part") == "all parts")
            .collect();
        let total = whole
            .iter()
            .find(|r| text(r, "day") == latest)
            .and_then(|r| number(r, "millions_per_tick"));
        let bars: String = table_rows
            .iter()
            .filter(|(pct, cells)| *pct >= 0.0 && cells[0] != "all parts")
            .take(5)
            .map(|(pct, cells)| super::snapshot::bar(&cells[0], &cells[1], pct / 100.0))
            .collect();
        shares.push_str(&format!(r#"<div><h3>{}{} · {} million <small>{}</small></h3><ul class="bars">{bars}</ul></div>"#,stage[..1].to_uppercase(),&stage[1..],show(total,""),moment(latest,false)));
        let runs = whole.iter().map(|r| Run {
            at: format!("{}T00:00:00Z", text(r, "day")),
            place: sheet
                .places
                .iter()
                .position(|p| *p == display(text(r, "place"))),
            sha: text(r, "sha").to_owned(),
            units: number(r, "units"),
            start: text(r, "start").to_owned(),
            way: Some(number(r, "over").map_or(0, |ticks| ticks as u64)),
            note: String::new(),
        });
        let runs: Vec<Run> = runs.collect();
        sheet.runs(stage, runs);
        let values = whole.iter().map(|r| number(r, "millions_per_tick"));
        let values: Vec<Option<f64>> = values.collect();
        let inner = format!(
            "{}{}",
            sheet.figure(Graph {
                id: format!("cost-chart-{stage}"),
                name: "All parts together",
                unit: "million instructions a tick",
                better: Some("lower"),
                runs: stage,
                lines: vec![("all parts".into(), values)],
                per_unit: true,
                counted: true,
                ..Graph::default()
            }),
            folded(
                "All parts · millions per tick",
                table_rows.len(),
                &table(
                    &head,
                    &numeric,
                    &table_rows.into_iter().map(|r| r.1).collect::<Vec<_>>()
                )
            )
        );
        section(
            &mut html,
            &format!("cost-{stage}"),
            &format!("{}{} game", stage[..1].to_uppercase(), &stage[1..]),
            "",
            &inner,
        );
    }
    if html.is_empty() {
        return r#"<p class="empty">No daily count yet.</p>"#.into();
    }
    format!(
        r#"<section class="snapshot"><h2>Instructions per tick</h2><div class="comparisons">{shares}</div></section><p class="note">Compare like maps only. Counting changed on 27 December from consecutive ticks to spaced samples.</p>{}{html}"#,
        settings(true)
    )
}

/// The browser's numbers that lead the page, with plain names.
const BROWSER: [(&str, &str, &str); 5] = [
    ("Optimized WASM gzip (bytes)", "Download", "kB"),
    (
        "Pressure snapshot latency p95 (µs)",
        "State update · slow case",
        "µs",
    ),
    ("sprites submitted over the script", "Pictures", ""),
    ("WebGL draw calls over the script", "Draw calls", ""),
    ("terrain tiles projected over the script", "Land tiles", ""),
];

/// One chart per browser number, the value of `dev` per commit.
pub(crate) fn browser(site: &Site, sheet: &mut Sheet) -> String {
    let mut by_metric: BTreeMap<&str, (Vec<Run>, Vec<Option<f64>>)> = BTreeMap::new();
    for r in &site.client {
        let Some(value) = number(r, "value") else {
            continue;
        };
        // Sizes of files read as kB.
        let file = text(r, "metric").ends_with("(bytes)");
        let value = if file { value / 1000.0 } else { value };
        let (runs, values) = by_metric.entry(text(r, "metric")).or_default();
        runs.push(Run {
            at: text(r, "when").to_owned(),
            sha: text(r, "sha").to_owned(),
            ..Run::default()
        });
        values.push(Some(value));
    }
    if by_metric.is_empty() {
        return r#"<p class="empty">No browser numbers yet.</p>"#.into();
    }
    let (mut large, mut others) = (vec![String::new(); BROWSER.len()], String::new());
    let mut still = Vec::new();
    let mut readings = vec![String::new(); BROWSER.len()];
    for (index, (metric, (runs, values))) in by_metric.into_iter().enumerate() {
        let lead = BROWSER.iter().position(|(known, ..)| *known == metric);
        if lead.is_none() && values.windows(2).all(|pair| pair[0] == pair[1]) {
            still.push(vec![
                escape(metric),
                show(values.first().copied().flatten(), ""),
            ]);
            continue;
        }
        let id = format!("client-{index}");
        sheet.runs(&id, runs);
        let size = if metric.ends_with("(bytes)") {
            "kB"
        } else {
            ""
        };
        let (name, unit) = lead.map_or((metric, size), |at| (BROWSER[at].1, BROWSER[at].2));
        if let Some(at) = lead {
            readings[at] = format!(
                "<div><dt>{name}</dt><dd>{} {unit}</dd></div>",
                show(values.last().copied().flatten(), "")
            );
        }
        let html = sheet.figure(Graph {
            id: id.clone(),
            name,
            technical: metric,
            unit,
            better: Some("lower"),
            // What the test scene holds changes with the art, not with our work.
            quiet: metric.contains("script"),
            runs: &id,
            lines: vec![(name.to_owned(), values)],
            ..Graph::default()
        });
        match lead {
            Some(at) => large[at] = html,
            None => others.push_str(&html),
        }
    }
    let count = still.len();
    format!(
        r#"<section><h2>Latest · test scene</h2><dl class="readings">{}</dl></section>{}<section><div class="graphs large">{}</div></section><div class="group"><details class="theme"><summary>Other numbers</summary><div class="graphs">{others}</div></details><details class="theme"><summary>Unchanged since the first run<small>{count}</small></summary>{}</details></div>"#,
        readings.concat(),
        settings(false),
        large.concat(),
        table(&["Number", "Value"], &[false, true], &still)
    )
}

/// Runs of ci.yml on dev: how pushes ended, minutes per run and per job.
pub(crate) fn ci(site: &Site, sheet: &mut Sheet) -> String {
    let pushes: Vec<_> = site
        .ci_runs
        .iter()
        .filter(|r| text(r, "event") == "push")
        .collect();
    let mut html = super::snapshot::pushes(&pushes);
    html.push_str(&settings(false));
    let minutes: Vec<Point> = pushes
        .iter()
        .filter(|r| matches!(text(r, "result"), "success" | "failure"))
        .filter_map(|r| {
            Some(Point {
                at: text(r, "when").to_owned(),
                value: number(r, "minutes")?,
                tip: format!(
                    "{} · {} · {}",
                    text(r, "sha"),
                    text(r, "result"),
                    text(r, "title")
                ),
            })
        })
        .collect();
    let whole = chart(
        sheet,
        "run-minutes",
        "Minutes for a whole run",
        "from the first job's start to the last job's end, runs that passed or failed",
        "min",
        Some("lower"),
        vec![("minutes".into(), minutes)],
    );
    html.push_str(&format!(
        r#"<section class="graphs large">{whole}</section>"#
    ));
    let mut jobs: BTreeMap<&str, Vec<Point>> = BTreeMap::new();
    for r in &site.ci_jobs {
        let Some(value) = number(r, "median_minutes") else {
            continue;
        };
        jobs.entry(text(r, "job")).or_default().push(Point {
            at: format!("{}T00:00:00Z", text(r, "day")),
            value,
            tip: format!(
                "{} · {} · {value:.1} min over {} jobs",
                text(r, "day"),
                text(r, "job"),
                show(number(r, "jobs"), "")
            ),
        });
    }
    let mut longest: Vec<(&str, Vec<Point>)> = jobs.into_iter().collect();
    longest.sort_by(|a, b| {
        let last = |points: &[Point]| points.last().map_or(0.0, |p| p.value);
        last(&b.1).total_cmp(&last(&a.1))
    });
    let charts: String = longest
        .into_iter()
        .enumerate()
        .map(|(index, (job, points))| {
            chart(
                sheet,
                &format!("job-{index}"),
                job,
                "",
                "min",
                Some("lower"),
                vec![(job.to_owned(), points)],
            )
        })
        .collect();
    section(
        &mut html,
        "jobs",
        "Minutes per job · daily median",
        "",
        &format!(r#"<div class="graphs">{charts}</div>"#),
    );
    let recent: Vec<Vec<String>> = site
        .ci_runs
        .iter()
        .rev()
        .take(60)
        .map(|r| {
            vec![
                moment(text(r, "when"), true),
                escape(text(r, "event")),
                escape(text(r, "result")),
                show(number(r, "minutes"), ""),
                escape(text(r, "longest_job")),
                escape(text(r, "failed_jobs")),
                escape(text(r, "title")),
            ]
        })
        .collect();
    html.push_str(&folded(
        "The latest runs",
        recent.len(),
        &table(
            &[
                "When",
                "Event",
                "Result",
                "Minutes",
                "Longest job",
                "Failed jobs",
                "Commit",
            ],
            &[false, false, false, true, false, false, false],
            &recent,
        ),
    ));
    html
}
