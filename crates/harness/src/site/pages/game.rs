//! Today's page and the three stage pages: the owner's first metrics page.
use super::layout::{Point, change_cell, chart, section, show, table};
use crate::ci_report::{chart::Axis, format::escape};
use crate::site::{
    Site,
    game::{self, STAGES, number, text},
};
use std::fmt::Write;

fn day(at: &str) -> &str {
    at.get(..10).unwrap_or(at)
}

/// The sentence under the title of Today: what has been measured.
fn lede(site: &Site) -> String {
    let rows = &site.stage_rows;
    let Some(first) = rows.first() else {
        return r#"<p class="lede">No stage game measured yet.</p>"#.into();
    };
    let mut shas: Vec<&str> = rows.iter().map(|r| text(r, "sha")).collect();
    shas.sort_unstable();
    shas.dedup();
    let late = rows
        .iter()
        .rfind(|r| text(r, "stage") == "late" && number(r, "size.units").is_some());
    let units = late.and_then(|r| number(r, "size.units"));
    let unwatched = late
        .and_then(|r| Some(number(r, "size.units_as_groups")? / units? * 100.0))
        .map_or("—".to_owned(), |p| format!("{p:.0}"));
    // The place of the newest game: a return to an earlier map is a move too.
    let place = site
        .stage_rows
        .last()
        .and_then(|r| number(r, "list"))
        .and_then(|list| site.stretches.get((list as usize).checked_sub(1)?))
        .map_or("—", |s| s.place.as_str());
    format!(
        r#"<p class="lede">Since <b>{}</b>, CI has measured <b>{}</b> commits of <code>dev</code>, each on three stages of a real nightly game. The game moved to a new place <b>{}</b> times; the latest is <b>{}</b>, with <b>{}</b> units at its late stage, <b>{unwatched}</b>% of them on land nobody watches.</p>"#,
        day(game::text(first, "when")),
        shas.len(),
        game::moves(&site.stage_rows),
        escape(place),
        show(units, "size.units"),
    )
}

fn places_list(site: &Site) -> String {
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
fn scoreboard(site: &Site) -> String {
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
    table(
        &[
            "Metric", "Early", "Change", "Middle", "Change", "Late", "Change",
        ],
        &[false, true, true, true, true, true, true],
        &rows,
    )
}

/// The page body of Today, before the CI and delivery parts.
pub(crate) fn today(site: &Site, html: &mut String) {
    html.push_str(&lede(site));
    section(
        html,
        "places",
        "Where the nightly game was played",
        "A line breaks where the nightly game moved to another place, because a new place is a different game: compare inside a stretch, not across a break. \"Like for like\" is the change inside each stretch, added up over the stretches.",
        &places_list(site),
    );
    section(
        html,
        "key",
        "The metrics that decide \"no worse\", on the three stages",
        "Latest value on the newest commit, then the like-for-like change since the first measured commit. Green and red say whether the change goes the way the metric should; grey metrics have no better side. A dash means the numbers are too small to compare.",
        &scoreboard(site),
    );
}

const STAGE_NOTES: [(&str, &str); 3] = [
    (
        "the nightly game at tick 18,000",
        "The only stage where instructions are counted on every push. Counts before 3 December 11:48 UTC covered one thread only and are left out. The daily count on all three stages is under \"Cost by part\".",
    ),
    (
        "the nightly game at tick 72,000",
        "Instructions are not counted on this stage on a push, because that takes over half an hour: they are counted once a day, under \"Cost by part\". The cost rows below are runner time, which moves by tens of percent on the same game.",
    ),
    (
        "the nightly game at tick 216,000",
        "Instructions are not counted on this stage on a push, because that takes over half an hour: they are counted once a day, under \"Cost by part\". The cost rows below are runner time, which moves by tens of percent on the same game.",
    ),
];

/// One stage page: a chart per tracked row, grouped, with its change; then
/// the rows that have no history on this stage.
pub(crate) fn stage(site: &Site, index: usize) -> (String, String) {
    let stage = STAGES[index];
    let (tick, note) = STAGE_NOTES[index];
    let title = format!("{}{} stage: {tick}", stage[..1].to_uppercase(), &stage[1..]);
    let mut html = String::new();
    let _ = write!(html, r#"<p class="note">{}</p>"#, escape(note));
    let rows: Vec<_> = site
        .stage_rows
        .iter()
        .filter(|r| text(r, "stage") == stage)
        .collect();
    let mut groups: Vec<&str> = Vec::new();
    for t in &site.tracked {
        let group = game::group_of(&t.path, t.kind.as_deref());
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    let mut missing = Vec::new();
    for group in groups {
        let mut cards = String::new();
        for t in site
            .tracked
            .iter()
            .filter(|t| game::group_of(&t.path, t.kind.as_deref()) == group)
        {
            let points: Vec<Point> = rows
                .iter()
                .filter_map(|r| {
                    let value = number(r, &t.path)?;
                    Some(Point {
                        at: text(r, "when").to_owned(),
                        stretch: number(r, "list").unwrap_or(0.0) as usize,
                        value,
                        tip: format!(
                            "{} · {} · {}",
                            text(r, "place"),
                            text(r, "sha"),
                            show(Some(value), &t.path)
                        ),
                    })
                })
                .collect();
            if points.is_empty() {
                missing.push(vec![
                    escape(&t.label),
                    escape(group),
                    escape(game::measured(false, &t.path)),
                ]);
                continue;
            }
            let c = game::change(&site.stage_rows, stage, &t.path);
            let change = c.as_ref().and_then(|c| c.change);
            // A per-mille row is drawn in percent, as its heading and tips show it.
            let points = if t.path.ends_with("_permille") {
                points
                    .into_iter()
                    .map(|p| Point {
                        value: p.value / 10.0,
                        ..p
                    })
                    .collect()
            } else {
                points
            };
            let _ = write!(
                cards,
                "<div><h3>{} · {} · {}</h3>{}</div>",
                escape(&t.label),
                show(c.map(|c| c.latest), &t.path),
                change_cell(change, game::tone(change, t.better.as_deref())),
                chart(
                    &format!("{stage}-{}", t.path.replace('.', "-")),
                    &t.label,
                    Axis::Count,
                    vec![(t.label.clone(), points)]
                )
            );
        }
        if !cards.is_empty() {
            section(
                &mut html,
                &group.replace(' ', "-"),
                group,
                "",
                &format!(r#"<div class="cards">{cards}</div>"#),
            );
        }
    }
    section(
        &mut html,
        "not-charted",
        "Tracked, but with no history on this stage",
        "Rows of gates/benchmark/rows.json that no stage game of this stage has measured yet.",
        &table(
            &["Metric", "Group", "Measured"],
            &[false, false, false],
            &missing,
        ),
    );
    (title, html)
}
