//! The first page: are we getting better? Four figures with their movement,
//! what moved them, and the numbers behind.
use super::{
    game::{places_list, runs, scoreboard},
    layout::{Point, chart, moment, pull, section, show},
};
use crate::{
    ci_report::format::escape,
    perf_comment::epoch_seconds,
    site::{
        Site,
        game::{self, number, text},
        look::{Graph, Run, SCALE_NOTE, Sheet, points, settings, visits},
        plain::plain,
        scale::{self, FEW, Point as Placed},
        store::Row,
    },
};
use std::{collections::BTreeMap, fmt::Write};

const WORK: &str = "cost.counted.per_tick_per_unit";
const DOWNLOAD: &str = "Optimized WASM gzip (bytes)";
const DAY: i64 = 86_400;
/// Games on each side of a step whose middles are compared.
const SIDE: usize = 3;

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// How many steps the page shows, and how many pull requests of one stand open.
const STEPS: usize = 5;
const OPEN: usize = 3;
/// A row that starts below this can grow many times over and still mean little.
const EMPTY: f64 = 20.0;

/// The jumps of a line between two commits of one visit to a place: where,
/// and by how many percent. Only the largest of neighbouring ones counts.
pub(crate) fn steps(runs: &[Run], values: &[Option<f64>], least: f64) -> Vec<(usize, usize, f64)> {
    let visit = visits(runs, true);
    let known: Vec<(usize, f64)> = values
        .iter()
        .enumerate()
        .filter_map(|(at, value)| Some((at, (*value).filter(|v| *v > 0.0)?)))
        .collect();
    let mut found: Vec<(usize, f64)> = Vec::new();
    for at in SIDE..(known.len() + 1).saturating_sub(SIDE) {
        let around = &known[at - SIDE..at + SIDE];
        if around.iter().any(|(i, _)| visit[*i] != visit[known[at].0]) {
            continue;
        }
        let middle = |games: &[(usize, f64)]| median(games.iter().map(|g| g.1).collect());
        let percent = (middle(&around[SIDE..]) / middle(&around[..SIDE]) - 1.0) * 100.0;
        // The step stands between these two commits only if they show it too.
        let own = (known[at].1 / known[at - 1].1 - 1.0) * 100.0;
        if percent.abs() >= least && own * percent > 0.0 && own.abs() >= percent.abs() / 2.0 {
            found.push((at, percent));
        }
    }
    found.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    let mut kept: Vec<(usize, f64)> = Vec::new();
    for step in found {
        if kept.iter().all(|k| k.0.abs_diff(step.0) >= SIDE) {
            kept.push(step);
        }
    }
    kept.into_iter()
        .map(|(at, percent)| (known[at - 1].0, known[at].0, percent))
        .collect()
}

/// The pull requests merged after commit `before` up to commit `after`.
fn between(site: &Site, before: &str, after: &str) -> String {
    let at = |sha: &str| {
        site.pulls
            .iter()
            .position(|p| text(p, "sha").starts_with(sha))
    };
    let (Some(from), Some(to)) = (at(before), at(after)) else {
        return escape(after);
    };
    let mine = site.pulls.get(from + 1..=to).unwrap_or_default();
    let link = |row: &Row| {
        let number = number(row, "number").unwrap_or(0.0);
        format!("{} {}", pull(number), escape(text(row, "title")))
    };
    match mine {
        [] => escape(after),
        [one] => link(one),
        _ => {
            let all: String = mine
                .iter()
                .map(|p| format!("<li>{}</li>", link(p)))
                .collect();
            if mine.len() <= OPEN {
                return format!("One or more of these:<ul>{all}</ul>");
            }
            format!(
                "<details><summary>One or more of {} pull requests</summary><ul>{all}</ul></details>",
                mine.len()
            )
        }
    }
}

fn since(run: Option<&Run>) -> String {
    run.map_or(String::new(), |r| moment(&r.at, false))
}

/// A change as people say it: `−26%`, or `5 times as much` where percents say nothing.
fn said(percent: f64) -> String {
    if percent >= 300.0 {
        return format!("{:.0} times as much", percent / 100.0 + 1.0);
    }
    let sign = if percent < 0.0 { "−" } else { "+" };
    format!("{sign}{:.0}%", percent.abs())
}

/// Runs and values of one browser size, in kB.
fn client(site: &Site, metric: &str) -> (Vec<Run>, Vec<Option<f64>>) {
    let mine = site.client.iter().filter(|r| text(r, "metric") == metric);
    mine.map(|r| {
        let run = Run {
            at: text(r, "when").to_owned(),
            sha: text(r, "sha").to_owned(),
            ..Run::default()
        };
        (run, number(r, "value").map(|bytes| bytes / 1000.0))
    })
    .unzip()
}

/// The change of a line without places: its last three values against its first three.
fn plain_change(values: &[Option<f64>]) -> Option<f64> {
    let known: Vec<f64> = values.iter().flatten().copied().collect();
    let edge = SIDE.min(known.len());
    let first = median(known[..edge].to_vec());
    let last = median(known[known.len() - edge..].to_vec());
    (first > 0.0).then(|| (last / first - 1.0) * 100.0)
}

fn better(what: &str, change: Option<f64>, from: String) -> Option<String> {
    let change = change.filter(|c| c.abs() >= 1.0)?;
    let (word, tone) = if change < 0.0 {
        ("down", "good")
    } else {
        ("up", "bad")
    };
    Some(format!(
        r#"{what} is <b class="{tone}">{word} {:.0}%</b> since {}"#,
        change.abs(),
        escape(&from)
    ))
}

/// Per day: pushes to dev that passed, of those that ended.
fn passed(site: &Site) -> Vec<Point> {
    let mut days: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for run in site.ci_runs.iter().filter(|r| text(r, "event") == "push") {
        let day = days
            .entry(text(run, "when").get(..10).unwrap_or(""))
            .or_default();
        match text(run, "result") {
            "success" => day.0 += 1.0,
            "failure" => day.1 += 1.0,
            _ => {}
        }
    }
    super::whole_days(&mut days, &site.generated_at);
    days.into_iter()
        .filter(|(_, (good, bad))| good + bad > 0.0)
        .map(|(day, (good, bad))| Point {
            at: format!("{day}T00:00:00Z"),
            value: (good / (good + bad) * 100.0).round(),
            tip: format!("{good} passed, {bad} failed"),
        })
        .collect()
}

/// The points of a line for [`scale::moved`]: each with its visit in place of its place.
fn visited(runs: &[Run], values: &[Option<f64>], counted: bool) -> Vec<Placed> {
    let runs: Vec<Run> = visits(runs, counted)
        .into_iter()
        .zip(runs)
        .map(|(visit, run)| Run {
            place: Some(visit),
            ..run.clone()
        })
        .collect();
    points(&runs, values, false)
}

/// The server's work for one unit on the latest place, against the first games there.
fn work_now(site: &Site, runs: &[Run], values: &[Option<f64>]) -> Option<String> {
    let place = |run: &Run| Some(site.stretches.get(run.place?)?.place.as_str());
    let all = visited(runs, values, true);
    let last = all.last()?.place;
    let mine: Vec<Placed> = all.into_iter().filter(|p| p.place == last).collect();
    let from = moment(&crate::ci_report::calendar::iso(mine[0].at), false);
    // Of the last game that was counted: a newer one may be on another place already.
    let counted = values.iter().rposition(Option::is_some)?;
    let place = escape(place(&runs[counted])?);
    let first = |run: &Run| epoch_seconds(&run.at) == Some(mine[0].at);
    let before = runs.iter().position(first)?;
    let before = runs[..before].iter().rev().find_map(|run| run.way);
    if mine.len() < FEW && before.is_some_and(|way| runs[counted].way != Some(way)) {
        return Some(format!(
            "The server's work is counted another way since {from}, so it does not compare with the days before"
        ));
    }
    if mine.len() < FEW {
        return Some(format!(
            "The late game is on {place} since {from}, so the server's work does not compare with the days before"
        ));
    }
    better(
        &format!("The server's work for one unit on {place}"),
        scale::moved(&mine).map(|m| (m.by - 1.0) * 100.0),
        from,
    )
}

/// What moved most on the late game in the last week, inside the visits to a place.
fn movers(site: &Site, runs: &[Run], rows: &[&Row]) -> String {
    let newest = runs.last().and_then(|r| epoch_seconds(&r.at)).unwrap_or(0);
    let mut moved: Vec<(f64, bool, String, String)> = Vec::new();
    for t in &site.tracked {
        let Some(good) = t
            .better
            .as_deref()
            .filter(|b| *b != "neither" && !t.path.starts_with("necks."))
        else {
            continue;
        };
        let values: Vec<_> = rows.iter().map(|r| number(r, &t.path)).collect();
        let week: Vec<Placed> = visited(runs, &values, game::counted(&t.path))
            .into_iter()
            .filter(|p| p.at >= newest - 7 * DAY)
            .collect();
        let Some(found) = scale::moved(&week).filter(|_| week.len() >= 6) else {
            continue;
        };
        let change = (found.by - 1.0) * 100.0;
        if change.abs() < 5.0 || (change >= 300.0 && found.first < EMPTY) {
            continue;
        }
        let share = t.path.ends_with("_permille");
        let less = if share { found.sum < 0.0 } else { change < 0.0 };
        let words = if share {
            let sign = if less { "−" } else { "+" };
            format!("{sign}{:.0} points", found.sum.abs() / 10.0)
        } else {
            said(change)
        };
        moved.push((change, less == (good == "lower"), plain(t).name, words));
    }
    moved.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    let list = |title: &str, wanted: bool| {
        let mut html = format!("<div><h3>{title}</h3><ul>");
        let tone = if wanted { "good" } else { "bad" };
        for (_, _, name, words) in moved.iter().filter(|m| m.1 == wanted).take(6) {
            let _ = write!(
                html,
                r#"<li><span>{}</span><b class="{tone}">{}</b></li>"#,
                escape(name),
                words
            );
        }
        html + "</ul></div>"
    };
    format!(
        r#"<div class="movers">{}{}</div>"#,
        list("Better", true),
        list("Worse", false)
    )
}

/// Filled by `look/face.js` from the tournament's results.
const FACE: &str = r#"<a id="champion" href="ai.html"></a>
<figure id="newest"></figure>
<script type="module" src="face.js"></script>"#;

/// What stands in the band under the title, and the page.
pub(crate) fn today(site: &Site, sheet: &mut Sheet) -> (String, String) {
    let late: Vec<&Row> = site
        .stage_rows
        .iter()
        .filter(|r| text(r, "stage") == "late")
        .collect();
    let games = runs(&late);
    let of = |path: &str| -> Vec<Option<f64>> { late.iter().map(|r| number(r, path)).collect() };
    let (work, units) = (of(WORK), of("size.units"));
    let (downloads, bytes) = client(site, DOWNLOAD);
    let share = passed(site);
    sheet.runs("late", games.clone());
    sheet.runs("download", downloads.clone());

    let verdicts: Vec<String> = [
        work_now(site, &games, &work),
        better(
            "What the browser downloads",
            plain_change(&bytes),
            since(downloads.first()),
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    let lede = if verdicts.is_empty() {
        "Too little is measured yet to say".to_owned()
    } else {
        verdicts.join(". ")
    };
    let lead = format!(r#"<p class="lede">{lede}.</p>{FACE}"#);
    let mut html = crate::site::night::section(site.night.as_ref());
    html.push_str(&settings(false));
    html.push_str(r#"<section class="heroes" aria-label="The four figures">"#);
    let hero = |id: &str, name, technical, unit, better, runs, values| Graph {
        id: id.to_owned(),
        name,
        technical,
        unit,
        better,
        runs,
        lines: vec![(name.to_owned(), values)],
        ..Graph::default()
    };
    let mut speed = hero(
        "speed",
        "Speed: server work for one unit",
        "late game, as measured; the line breaks where the place, the size of the game or the way of counting changes",
        "instructions a tick",
        Some("lower"),
        "late",
        work.clone(),
    );
    speed.counted = true;
    html.push_str(&sheet.figure(speed));
    html.push_str(&sheet.figure(hero(
        "client",
        "Browser: what a player downloads",
        "the game's program, compressed",
        "kB",
        Some("lower"),
        "download",
        bytes.clone(),
    )));
    let mut size = hero(
        "size",
        "Size: units alive in the late game",
        "as measured; it follows the place that is played",
        "units",
        None,
        "late",
        units,
    );
    size.quiet = true;
    html.push_str(&sheet.figure(size));
    html.push_str(&chart(
        sheet,
        "health",
        "CI: pushes to dev that pass",
        "of a day's finished runs; a newer push cancels the others",
        "%",
        Some("higher"),
        vec![("passed".into(), share)],
    ));
    html.push_str("</section>");
    super::nights::section(&mut html, sheet, site);

    let mut found: Vec<(String, String, f64, String)> = Vec::new();
    let mut look = |what: &str, runs: &[Run], values: &[Option<f64>], least: f64| {
        let newest = runs.last().and_then(|r| epoch_seconds(&r.at)).unwrap_or(0);
        for (before, after, percent) in steps(runs, values, least) {
            let run = &runs[after];
            if epoch_seconds(&run.at).is_some_and(|at| at >= newest - 21 * DAY) {
                let why = between(site, &runs[before].sha, &run.sha);
                found.push((run.at.clone(), what.to_owned(), percent, why));
            }
        }
    };
    look("Server work, late game", &games, &work, 4.0);
    look("Browser download", &downloads, &bytes, 2.0);
    found.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
    found.truncate(STEPS);
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let list: String = found
        .into_iter()
        .map(|(at, what, percent, why)| {
            let tone = if percent < 0.0 { "good" } else { "bad" };
            format!(
                r#"<li><span>{}, {what}</span><b class="{tone}">{}</b><div>{why}</div></li>"#,
                moment(&at, false),
                said(percent)
            )
        })
        .collect();
    section(
        &mut html,
        "why",
        "What moved them",
        "The largest steps of the last three weeks between two measured commits on the same place, with what was merged between them. Which of several did it is not measured, and one game differs from the next by some percent on its own.",
        &format!(r#"<ul class="steps">{list}</ul>"#),
    );
    section(
        &mut html,
        "week",
        "This week in the late game",
        "The largest changes of the last seven days: the change inside each visit to a place, multiplied over the visits.",
        &movers(site, &games, &late),
    );
    let _ = write!(
        html,
        r#"<div class="group"><details class="theme" id="key"><summary>The metrics that decide "no worse"<small>{} metrics, three stages</small></summary><p class="note">Latest value on the newest commit, then the change inside each visit to a place, multiplied over the visits since the first measured commit. A dash means the numbers are too small to compare.</p>{}</details><details class="theme" id="places"><summary>Where the nightly game was played<small>{} places, {} moves</small></summary>{}</details><details class="theme"><summary>How places are brought to one scale</summary><p class="note">{SCALE_NOTE}</p></details></div>"#,
        site.tracked.iter().filter(|t| t.key).count(),
        scoreboard(site),
        site.stretches.len(),
        game::moves(&site.stage_rows),
        places_list(site),
    );
    let last = late.last().map(|r| show(number(r, "size.units"), ""));
    if let Some(units) = last {
        let mut shas: Vec<&str> = site.stage_rows.iter().map(|r| text(r, "sha")).collect();
        shas.sort_unstable();
        shas.dedup();
        let unseen = late.last().and_then(|r| {
            Some(number(r, "size.units_as_groups")? / number(r, "size.units")? * 100.0)
        });
        let unseen = unseen.map_or("—".to_owned(), |p| format!("{p:.0}"));
        let _ = write!(
            html,
            r#"<p class="note">CI has measured <b>{}</b> commits of <code>dev</code>, each on three stages of a nightly game. The latest late game has <b>{units}</b> units at its end, <b>{unseen}</b>% of them on land nobody watches.</p>"#,
            shas.len()
        );
    }
    (lead, html)
}

#[cfg(test)]
mod tests {
    use super::{Run, steps, visits};

    fn runs(places: &[usize]) -> Vec<Run> {
        let run = |place: &usize| Run {
            place: Some(*place),
            ..Run::default()
        };
        places.iter().map(run).collect()
    }

    #[test]
    fn a_step_is_found_between_its_two_commits_and_a_move_is_none() {
        let values = [
            100.0, 101.0, 100.0, 99.0, 80.0, 81.0, 80.0, 80.0, 500.0, 500.0, 500.0,
        ];
        let places = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1];
        let found = steps(&runs(&places), &values.map(Some), 4.0);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].0, found[0].1), (3, 4));
        assert!((found[0].2 + 20.0).abs() < 1.0, "{found:?}");
    }

    #[test]
    fn a_stage_of_another_size_on_the_same_place_is_no_step() {
        let mut games = runs(&[0; 8]);
        for (n, run) in games.iter_mut().enumerate() {
            run.units = Some(if n < 4 { 148_000.0 } else { 37_000.0 });
        }
        let values = [100.0, 100.0, 100.0, 100.0, 300.0, 300.0, 300.0, 300.0];
        assert!(steps(&games, &values.map(Some), 4.0).is_empty());
    }

    #[test]
    fn another_way_of_counting_is_no_step_and_breaks_counts_only() {
        let mut games = runs(&[0; 8]);
        for (n, run) in games.iter_mut().enumerate() {
            run.way = Some(if n < 4 { 0 } else { 210 });
        }
        let values = [100.0, 100.0, 100.0, 100.0, 130.0, 130.0, 130.0, 130.0];
        assert!(steps(&games, &values.map(Some), 4.0).is_empty());
        assert_eq!(visits(&games, true), [0, 0, 0, 0, 1, 1, 1, 1]);
        assert_eq!(visits(&games, false), [0; 8]);
    }

    #[test]
    fn one_odd_game_is_no_step() {
        let values = [100.0, 100.0, 100.0, 150.0, 100.0, 100.0, 100.0];
        assert!(steps(&runs(&[0; 7]), &values.map(Some), 4.0).is_empty());
    }
}
