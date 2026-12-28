//! Delivery (pull requests merged into dev) and contributors (who merged them).
//! A pull request row holds what GitHub says of it and what `make ship`
//! recorded: the delivery line of its review marker and the trailers of its
//! merge commit (docs/post-push.md, written by #1545).
use super::layout::{Point, chart, folded, moment, pull, show, table};
use crate::ci_report::format::escape;
use crate::site::{
    Site,
    game::{number, text},
    look::{Sheet, settings},
    store::Row,
};
use std::collections::BTreeMap;

fn hours(row: &Row) -> Option<f64> {
    let at = |field| crate::perf_comment::epoch_seconds(text(row, field));
    Some((at("merged_at")? - at("created_at")?) as f64 / 3600.0)
}

/// The mean of the values present; `None` when no pull request recorded any.
fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (n > 0).then(|| {
        if n % 2 == 1 {
            values[n / 2]
        } else {
            (values[n / 2 - 1] + values[n / 2]) / 2.0
        }
    })
}

/// Who a pull request is from: the agent's runtime and model, else the GitHub author.
pub(crate) fn contributor(row: &Row) -> String {
    // A merge with no `Lane` trailer predates the trailers (step 0 of #1544).
    if text(row, "lane").is_empty() {
        return format!("{} (no trailer)", text(row, "author"));
    }
    let part = |field: &str| match text(row, field) {
        "" => "unknown",
        value => value,
    };
    format!("{} · {}", part("runtime"), part("model"))
}

/// Of the merges with trailers, how many name no model: the share of
/// `Agent-Model: unknown` stays on the page until it is gone.
pub(crate) fn unknown_models(pulls: &[Row]) -> (usize, usize) {
    let tagged: Vec<&Row> = pulls
        .iter()
        .filter(|r| !text(r, "lane").is_empty())
        .collect();
    let unknown = tagged
        .iter()
        .filter(|r| matches!(text(r, "model"), "" | "unknown"))
        .count();
    (unknown, tagged.len())
}

pub(crate) fn delivery(site: &Site, sheet: &mut Sheet) -> String {
    let pulls = &site.pulls;
    if pulls.is_empty() {
        return r#"<p class="empty">No merged pull request collected yet.</p>"#.into();
    }
    let mut per_day: BTreeMap<String, (u32, Vec<f64>, Vec<f64>)> = BTreeMap::new();
    for row in pulls {
        let day = text(row, "merged_at").get(..10).unwrap_or("").to_owned();
        let entry = per_day.entry(day).or_default();
        entry.0 += 1;
        entry.1.extend(hours(row));
        entry.2.extend(number(row, "grade"));
    }
    super::whole_days(&mut per_day, &site.generated_at);
    let point = |day: &str, value: f64, tip: String| Point {
        at: format!("{day}T00:00:00Z"),
        value,
        tip,
    };
    let merged = per_day
        .iter()
        .map(|(d, e)| point(d, f64::from(e.0), format!("{d} · {} merged", e.0)))
        .collect();
    let time = per_day
        .iter()
        .filter_map(|(d, e)| {
            median(e.1.clone()).map(|h| point(d, h, format!("{d} · median {h:.1} h to merge")))
        })
        .collect();
    let mut html = settings(false);
    let merged = chart(
        sheet,
        "merged-chart",
        "Pull requests merged a day",
        "",
        "",
        None,
        vec![("merged".into(), merged)],
    );
    let time = chart(
        sheet,
        "to-merge",
        "From opening to merge",
        "the middle of each day's pull requests",
        "hours",
        Some("lower"),
        vec![("hours".into(), time)],
    );
    html.push_str(&format!(
        r#"<section class="graphs large">{merged}{time}</section>"#
    ));
    // Merged, hours to merge, and the rounds and reships of those with delivery data.
    type Lane = (u32, Vec<f64>, Vec<f64>, Vec<f64>);
    let mut lanes: BTreeMap<String, Lane> = BTreeMap::new();
    for row in pulls {
        let lane = match text(row, "lane") {
            "" => "not recorded".to_owned(),
            lane => lane.to_owned(),
        };
        let entry = lanes.entry(lane).or_default();
        entry.0 += 1;
        entry.1.extend(hours(row));
        entry.2.extend(number(row, "rounds"));
        entry.3.extend(number(row, "reships"));
    }
    let mut lane_rows: Vec<(u32, Vec<String>)> = lanes
        .into_iter()
        .map(|(lane, (count, h, rounds, reships))| {
            (
                count,
                vec![
                    escape(&lane),
                    count.to_string(),
                    median(h).map_or("—".into(), |h| format!("{h:.1}")),
                    mean(&rounds).map_or("—".into(), |m| format!("{m:.1}")),
                    mean(&reships).map_or("—".into(), |m| format!("{m:.2}")),
                ],
            )
        })
        .collect();
    lane_rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    html.push_str(&super::snapshot::merged(&lane_rows));
    html.push_str(&folded(
        "All lanes",
        lane_rows.len(),
        &table(
            &[
                "Lane",
                "Merged",
                "Median hours",
                "Review rounds per PR",
                "Reships per PR",
            ],
            &[false, true, true, true, true],
            &lane_rows.into_iter().map(|r| r.1).collect::<Vec<_>>(),
        ),
    ));
    let recent: Vec<Vec<String>> = pulls
        .iter()
        .rev()
        .take(80)
        .map(|r| {
            vec![
                pull(number(r, "number").unwrap_or(0.0)),
                moment(text(r, "merged_at"), true),
                escape(text(r, "title")),
                escape(text(r, "lane")),
                escape(text(r, "tier")),
                show(number(r, "grade"), ""),
                show(number(r, "rounds"), ""),
                hours(r).map_or("—".into(), |h| format!("{h:.1}")),
                format!(
                    "+{} −{}",
                    show(number(r, "additions"), ""),
                    show(number(r, "deletions"), "")
                ),
                escape(&contributor(r)),
            ]
        })
        .collect();
    html.push_str(&folded(
        "Merged lately",
        recent.len(),
        &table(
            &[
                "PR", "Merged", "Title", "Lane", "Tier", "Grade", "Rounds", "Hours", "Lines",
                "From",
            ],
            &[
                false, false, false, false, false, true, true, true, true, false,
            ],
            &recent,
        ),
    ));
    html
}

pub(crate) fn contributors(site: &Site) -> String {
    #[derive(Default)]
    struct Tally {
        merged: u32,
        added: f64,
        removed: f64,
        grades: Vec<f64>,
        reverts: u32,
        sessions: std::collections::BTreeSet<String>,
    }
    let mut people: BTreeMap<String, Tally> = BTreeMap::new();
    for row in &site.pulls {
        let tally = people.entry(contributor(row)).or_default();
        tally.merged += 1;
        tally.added += number(row, "additions").unwrap_or(0.0);
        tally.removed += number(row, "deletions").unwrap_or(0.0);
        tally.grades.extend(number(row, "grade"));
        if text(row, "title").starts_with("Revert") {
            tally.reverts += 1;
        }
        match text(row, "session") {
            "" | "unknown" => {}
            session => {
                tally.sessions.insert(session.to_owned());
            }
        }
    }
    let mut rows: Vec<(u32, Vec<String>)> = people
        .into_iter()
        .map(|(who, t)| {
            let grade = median(t.grades).map_or("—".into(), |g| format!("{g:.1}"));
            (
                t.merged,
                vec![
                    escape(&who),
                    t.merged.to_string(),
                    t.sessions.len().to_string(),
                    show(Some(t.added), ""),
                    show(Some(t.removed), ""),
                    grade,
                    t.reverts.to_string(),
                ],
            )
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    format!(
        r#"{}<p class="note">{} Earlier merges use the GitHub author.</p>{}"#,
        super::snapshot::merged(&rows),
        unknown_line(&site.pulls),
        folded(
            "All contributors",
            rows.len(),
            &table(
                &[
                    "Contributor",
                    "Merged",
                    "Sessions",
                    "Lines added",
                    "Lines removed",
                    "Median grade",
                    "Reverts"
                ],
                &[false, true, true, true, true, true, true],
                &rows.into_iter().map(|r| r.1).collect::<Vec<_>>()
            )
        )
    )
}

fn unknown_line(pulls: &[Row]) -> String {
    let (unknown, tagged) = unknown_models(pulls);
    if tagged == 0 {
        return "No tagged merges yet.".into();
    }
    format!(
        "Unknown model on <b>{unknown}</b> of <b>{tagged}</b> tagged merges ({:.0}%).",
        unknown as f64 * 100.0 / tagged as f64
    )
}
