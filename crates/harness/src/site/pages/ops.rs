//! Cost by part of the tick, the browser numbers and CI health.
use super::layout::{Point, chart, section, show, table};
use crate::ci_report::{chart::Axis, format::escape};
use crate::site::{
    Site,
    game::{STAGES, number, text},
};
use std::collections::BTreeMap;

/// Millions of instructions per tick by part, per stage, from the daily run.
pub(crate) fn cost(site: &Site) -> String {
    let mut html = String::new();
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
        let mut head = vec!["Part".to_owned(), format!("Share on {latest}")];
        head.extend(shown_days.iter().map(|d| (*d).to_owned()));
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
        let all: Vec<Point> = rows
            .iter()
            .filter(|r| text(r, "part") == "all parts")
            .filter_map(|r| {
                Some(Point {
                    at: format!("{}T00:00:00Z", text(r, "day")),
                    stretch: 0,
                    value: number(r, "millions_per_tick")?,
                    tip: format!(
                        "{} · {} · {} units",
                        text(r, "day"),
                        text(r, "place"),
                        show(number(r, "units"), "")
                    ),
                })
            })
            .collect();
        let inner = format!(
            "{}{}",
            chart(
                &format!("cost-chart-{stage}"),
                "all parts",
                Axis::Count,
                vec![("millions of instructions per tick".into(), all)]
            ),
            table(
                &head,
                &numeric,
                &table_rows.into_iter().map(|r| r.1).collect::<Vec<_>>()
            )
        );
        section(
            &mut html,
            &format!("cost-{stage}"),
            &format!("{stage} stage"),
            "",
            &inner,
        );
    }
    if html.is_empty() {
        html = r#"<p class="empty">No daily count yet.</p>"#.into();
    }
    format!(
        r#"<p class="note">Once a day CI counts instructions on all three stages, on every thread, over the first 20 ticks of the measured window, and splits them by part of the tick. Millions of instructions per tick; the share is of the latest day. A day on another place is a different game.</p>{html}"#
    )
}

/// One chart per browser number, the value of `dev` per commit.
pub(crate) fn browser(site: &Site) -> String {
    let mut by_metric: BTreeMap<&str, Vec<Point>> = BTreeMap::new();
    for r in &site.client {
        let Some(value) = number(r, "value") else {
            continue;
        };
        by_metric.entry(text(r, "metric")).or_default().push(Point {
            at: text(r, "when").to_owned(),
            stretch: 0,
            value,
            tip: format!("{} · {}", text(r, "sha"), show(Some(value), "")),
        });
    }
    if by_metric.is_empty() {
        return r#"<p class="empty">No browser numbers yet.</p>"#.into();
    }
    let mut cards = String::new();
    for (index, (metric, points)) in by_metric.into_iter().enumerate() {
        let latest = points.last().map(|p| p.value);
        cards.push_str(&format!(
            "<div><h3>{} · {}</h3>{}</div>",
            escape(metric),
            show(latest, ""),
            chart(
                &format!("client-{index}"),
                metric,
                Axis::Count,
                vec![(metric.to_owned(), points)]
            )
        ));
    }
    format!(
        r#"<p class="note">The client bundle size and what the browser draws, as the CI comment of each pull request gives them for <code>dev</code>.</p><div class="cards">{cards}</div>"#
    )
}

/// Runs of ci.yml on dev: how pushes ended, minutes per run and per job.
pub(crate) fn ci(site: &Site) -> String {
    let pushes: Vec<_> = site
        .ci_runs
        .iter()
        .filter(|r| text(r, "event") == "push")
        .collect();
    let count = |result: &str| {
        pushes
            .iter()
            .filter(|r| text(r, "result") == result)
            .count()
    };
    let mut html = format!(
        r#"<p class="lede">Of <b>{}</b> runs on pushes to <code>dev</code>, <b>{}</b> passed, <b>{}</b> failed and <b>{}</b> were cancelled.</p>"#,
        pushes.len(),
        count("success"),
        count("failure"),
        count("cancelled")
    );
    let minutes: Vec<Point> = pushes
        .iter()
        .filter_map(|r| {
            Some(Point {
                at: text(r, "when").to_owned(),
                stretch: 0,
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
    section(
        &mut html,
        "minutes",
        "Minutes per run on a push to dev",
        "From the first job's start to the last job's end.",
        &chart(
            "run-minutes",
            "minutes",
            Axis::Minutes,
            vec![("minutes".into(), minutes)],
        ),
    );
    let mut jobs: BTreeMap<&str, Vec<Point>> = BTreeMap::new();
    for r in &site.ci_jobs {
        let Some(value) = number(r, "median_minutes") else {
            continue;
        };
        jobs.entry(text(r, "job")).or_default().push(Point {
            at: format!("{}T00:00:00Z", text(r, "day")),
            stretch: 0,
            value,
            tip: format!(
                "{} · {} · {value:.1} min over {} jobs",
                text(r, "day"),
                text(r, "job"),
                show(number(r, "jobs"), "")
            ),
        });
    }
    section(
        &mut html,
        "jobs",
        "Median minutes per job, by day",
        "Jobs of runs on pushes to dev.",
        &chart(
            "job-minutes",
            "jobs",
            Axis::Minutes,
            jobs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        ),
    );
    let recent: Vec<Vec<String>> = site
        .ci_runs
        .iter()
        .rev()
        .take(60)
        .map(|r| {
            vec![
                escape(text(r, "when")),
                escape(text(r, "event")),
                escape(text(r, "result")),
                show(number(r, "minutes"), ""),
                escape(text(r, "longest_job")),
                escape(text(r, "failed_jobs")),
                escape(text(r, "title")),
            ]
        })
        .collect();
    section(
        &mut html,
        "runs",
        "The latest runs",
        "",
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
    );
    html
}
