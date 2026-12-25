//! The page: one row per scenario with its gap, the normal spread and the
//! price; each opens to its figures, a chart over time and where the men stand.
use super::{Figure, Measured, Places, Scenario, Side, measured};
use crate::{
    ci_report::format::{escape, signed},
    site::{
        look::Sheet,
        pages::layout::{Point, chart, show},
        store::Row,
    },
};
use std::fmt::Write;

const STYLE: &str = include_str!("style.css");
/// The groups in the order of issue #2578, by the start of the scenario's id.
const GROUPS: [(&str, &str); 8] = [
    ("e", "Economy"),
    ("m", "Marches"),
    ("f", "Fights"),
    ("b", "Attacks on a town"),
    ("n", "Ships"),
    ("w", "Whole games"),
    ("t", "Looking away and back"),
    ("save", "Fights of a played game"),
];
/// The unit of a figure that is 1 for a run that was won and 0 for a lost one.
const WON: &str = "won";

/// The group of an id: its place in [`GROUPS`] and its name.
fn group(id: &str) -> (usize, &'static str) {
    let word: String = id
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_lowercase();
    let at = GROUPS.iter().position(|(start, _)| *start == word);
    at.map_or((GROUPS.len(), "Other"), |at| (at, GROUPS[at].1))
}

/// The numbers of an id, so that `f1-200` comes before `f1-1000`.
fn numbers(id: &str) -> Vec<u64> {
    id.split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect()
}

/// The last measurement of each scenario, in the order of [`GROUPS`].
fn latest(all: &[Measured]) -> Vec<&Measured> {
    let mut out: Vec<&Measured> = Vec::new();
    for one in all {
        match out.iter_mut().find(|o| o.scenario.id == one.scenario.id) {
            Some(old) if old.when <= one.when => *old = one,
            Some(_) => {}
            None => out.push(one),
        }
    }
    out.sort_by_key(|m| {
        let id = m.scenario.id.as_str();
        (group(id).0, numbers(id), id)
    });
    out
}

fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "–".into(), |v| format!("{:.1}%", v.abs()))
}

/// What unseen play costs of full play, in percent.
fn price(scenario: &Scenario) -> Option<f64> {
    let price = scenario.price?;
    (price.watched > 0.0).then(|| 100.0 * price.unwatched / price.watched)
}

fn cell(label: &str, value: &str, note: &str) -> String {
    format!(
        r#"<span class="cell"><i>{label}</i><b>{value}</b><small>{}</small></span>"#,
        escape(note)
    )
}

fn row(scenario: &Scenario) -> String {
    let headline = scenario.headline();
    let verdict = match scenario.differs() {
        Some(true) => r#"<small class="bad">differs from full play</small>"#,
        Some(false) => r#"<small class="good">no more than full runs differ</small>"#,
        None => "<small>too few runs to judge</small>",
    };
    let gap = headline
        .and_then(|f| f.gap_pct)
        .map_or_else(|| "–".into(), signed);
    format!(
        r#"<summary><span class="name"><b>{}</b>{verdict}</span>{}{}{}</summary>"#,
        escape(&scenario.name),
        cell("Gap", &gap, headline.map_or("", |f| &f.name)),
        cell(
            "Normal spread",
            &percent(headline.and_then(|f| f.spread_pct)),
            "between full runs of one start"
        ),
        cell(
            "Price",
            &price(scenario).map_or_else(|| "–".into(), |p| format!("{p:.0}%")),
            "of full play"
        ),
    )
}

fn amount(runs: &[f64], mean: f64, unit: &str) -> String {
    if unit == WON {
        let won = runs.iter().filter(|v| **v > 0.5).count();
        return format!("{won} of {}", runs.len());
    }
    if mean.abs() >= 100.0 {
        return show(Some(mean.round()), "");
    }
    show(Some((mean * 100.0).round() / 100.0), "")
}

/// Every run as a dot, the watched ones above, a stroke at each mean.
fn dots(figure: &Figure) -> String {
    let all = || figure.watched.iter().chain(&figure.unwatched).copied();
    let (low, high) = (
        all().fold(f64::INFINITY, f64::min),
        all().fold(f64::NEG_INFINITY, f64::max),
    );
    if figure.unit == WON || high <= low {
        return String::new();
    }
    // In percent of the width, so that dots stay round at any width.
    let x = |v: f64| 2.0 + 96.0 * (v - low) / (high - low);
    let mut svg = String::from(r#"<svg aria-hidden="true">"#);
    let [watched, unwatched] = figure.means;
    for (class, y, runs, mean) in [
        ("watched", 8, &figure.watched, watched),
        ("unwatched", 22, &figure.unwatched, unwatched),
    ] {
        let _ = write!(
            svg,
            r#"<line class="lane" x1="0" x2="100%" y1="{y}" y2="{y}"/>"#
        );
        for run in runs {
            let _ = write!(
                svg,
                r#"<circle class="{class}" cx="{:.1}%" cy="{y}" r="4"/>"#,
                x(*run)
            );
        }
        let at = x(mean);
        let _ = write!(
            svg,
            r#"<line class="mean" x1="{at:.1}%" x2="{at:.1}%" y1="{}" y2="{}"/>"#,
            y - 7,
            y + 7
        );
    }
    svg.push_str("</svg>");
    svg
}

/// Said where some run has no such number: its men never arrived, or its army had no siege.
fn missing(figure: &Figure, of: [usize; 2]) -> String {
    let (watched, unwatched) = (figure.watched.len(), figure.unwatched.len());
    if [watched, unwatched] == of {
        return String::new();
    }
    format!(
        "<br><small>only {watched} of {} watched and {unwatched} of {} unseen runs have this number; compared are pairs that both have it</small>",
        of[0], of[1]
    )
}

/// `of` is how many runs the scenario has, watched and unwatched.
fn figure(figure: &Figure, of: [usize; 2]) -> String {
    let [watched, unwatched] = figure.means;
    let unit = if figure.unit == WON { "" } else { &figure.unit };
    let gap = figure
        .gap_pct
        .map_or_else(|| "–".into(), |g| format!("<b>{}</b>", signed(g)));
    let verdict = match figure.beyond_chance {
        Some(true) => r#"<small class="bad">more than chance</small>"#,
        Some(false) => "<small>within chance</small>",
        None => "",
    };
    format!(
        r#"<div class="figure"><span>{}<br><small>watched {}, unseen {} {}</small>{}</span><span class="gap">{gap}<br>{verdict}</span>{}</div>"#,
        escape(&figure.name),
        amount(&figure.watched, watched, &figure.unit),
        amount(&figure.unwatched, unwatched, &figure.unit),
        escape(unit),
        missing(figure, of),
        dots(figure)
    )
}

/// The colour of a side: the same in both maps, by its turn among all sides.
fn colour(names: &[&str], side: &str) -> usize {
    let turn = names.iter().position(|n| *n == side).unwrap_or(0);
    [0, 5, 2, 3][turn % 4]
}

fn map(title: &str, places: &Places, sides: &[Side], names: &[&str], most: u32) -> String {
    let mut svg = format!(
        r#"<figure><small>{title}</small><svg viewBox="0 0 {} {}" role="img" aria-label="Where the men stand at the end, {}">"#,
        places.columns,
        places.rows,
        title.to_lowercase()
    );
    for side in sides {
        for (at, count) in side.cells.iter().enumerate().filter(|(_, c)| **c > 0) {
            // The area of a mark follows its men; one man is still seen.
            let size = (f64::from(*count) / f64::from(most)).sqrt().max(0.25);
            let _ = write!(
                svg,
                r#"<rect class="s{}" x="{:.2}" y="{:.2}" width="{size:.2}" height="{size:.2}"/>"#,
                colour(names, &side.side),
                (at % places.columns) as f64 + (1.0 - size) / 2.0,
                (at / places.columns) as f64 + (1.0 - size) / 2.0,
            );
        }
    }
    svg.push_str("</svg></figure>");
    svg
}

fn maps(places: &Places) -> String {
    let both = || places.watched.iter().chain(&places.unwatched);
    let most = both().flat_map(|s| s.cells.iter()).copied().max();
    let Some(most) = most.filter(|m| *m > 0) else {
        return String::new();
    };
    let mut names: Vec<&str> = both().map(|s| s.side.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    let key: String = names
        .iter()
        .map(|name| {
            format!(
                r#"<span><svg viewBox="0 0 1 1" aria-hidden="true"><rect class="s{}" width="1" height="1"/></svg>{}</span>"#,
                colour(&names, name),
                escape(name)
            )
        })
        .collect();
    format!(
        r#"<h3>Where the men stand at the end</h3><div class="maps">{}{}</div><p class="key">{key}<span>one run each way; a larger mark is more men</span></p>"#,
        map("Watched", places, &places.watched, &names, most),
        map("Unseen", places, &places.unwatched, &names, most)
    )
}

/// The gap of each judged figure, one point per measurement.
fn over_time(all: &[Measured], scenario: &Scenario, sheet: &mut Sheet) -> String {
    let mine: Vec<&Measured> = all
        .iter()
        .filter(|m| m.scenario.id == scenario.id)
        .collect();
    if mine.len() < 2 {
        return r#"<p class="note">The chart over time starts with the second measurement.</p>"#
            .into();
    }
    let series = scenario
        .judged()
        .into_iter()
        .take(4)
        .map(|figure| {
            let points = mine
                .iter()
                .filter_map(|m| {
                    let then = m.scenario.figures.iter().find(|f| f.id == figure.id)?;
                    let gap = then.gap_pct?;
                    Some(Point {
                        at: m.when.clone(),
                        value: gap,
                        tip: format!("{} · {}: {}", m.sha, figure.name, signed(gap)),
                    })
                })
                .collect();
            (figure.name.clone(), points)
        })
        .collect();
    format!(
        "<h3>The gap over time</h3>{}",
        chart(
            sheet,
            &format!("gap-{}", scenario.id),
            "Unseen against full play",
            "",
            "%",
            None,
            series
        )
    )
}

fn scene(all: &[Measured], one: &Measured, sheet: &mut Sheet) -> String {
    let scenario = &one.scenario;
    let mut facts = vec![match scenario.runs {
        1 => "One run each way".to_owned(),
        runs => format!("{runs} runs each way"),
    }];
    if let Some(units) = scenario.units {
        facts.push(format!("{} units", show(Some(units as f64), "")));
    }
    if let Some(minutes) = scenario.game_minutes {
        facts.push(format!("{} minutes of game", show(Some(minutes), "")));
    }
    if let Some(price) = scenario.price {
        let work = if price.counted {
            "instructions"
        } else {
            "nanoseconds of processor time"
        };
        facts.push(format!(
            "{} {work} per unit and tick in full, {} unseen",
            show(Some(price.watched.round()), ""),
            show(Some(price.unwatched.round()), "")
        ));
    }
    facts.push(format!(
        "measured {} at {}",
        one.when.get(..10).unwrap_or(""),
        one.sha
    ));
    let most = |runs: fn(&Figure) -> usize| scenario.figures.iter().map(runs).max().unwrap_or(0);
    let of = [most(|f| f.watched.len()), most(|f| f.unwatched.len())];
    let figures: String = scenario.figures.iter().map(|f| figure(f, of)).collect();
    format!(
        r#"<details class="scene" id="{}">{}<div class="open"><p>{}</p><p class="note">{}.</p><p class="key"><span><svg viewBox="0 0 10 10" aria-hidden="true"><circle class="watched" cx="5" cy="5" r="4"/></svg>a watched run</span><span><svg viewBox="0 0 10 10" aria-hidden="true"><circle class="unwatched" cx="5" cy="5" r="4"/></svg>an unseen run</span><span>upright line: the mean compared</span><span>runs from different starts lie further apart than the normal spread</span></p>{figures}{}{}</div></details>"#,
        escape(&scenario.id),
        row(scenario),
        escape(&scenario.what),
        escape(&facts.join(", ")),
        over_time(all, scenario, sheet),
        scenario.places.as_ref().map(maps).unwrap_or_default(),
    )
}

/// The body of the page from the stored rows.
pub(crate) fn body(rows: &[Row], sheet: &mut Sheet) -> String {
    let all = measured(rows);
    let latest = latest(&all);
    let differ = latest
        .iter()
        .filter(|m| m.scenario.differs() == Some(true))
        .count();
    let mut html = format!(
        r#"<style>{STYLE}</style><p class="lede">Land that nobody looks at is played by simpler rules. Here the same scenes are played many times in full and many times by the simpler rules. In <b>{differ}</b> of <b>{}</b> scenes the two can be told apart.</p><p class="note">The gap is how far unseen play ends from full play. Full runs from the same start differ from each other too: that is the normal spread. The price is the work an unseen unit costs the server, against a watched one. Open a scene for its figures.</p>"#,
        latest.len()
    );
    let mut groups: Vec<&str> = Vec::new();
    for one in &latest {
        let name = group(&one.scenario.id).1;
        if !groups.contains(&name) {
            groups.push(name);
        }
    }
    for name in groups {
        let scenes: String = latest
            .iter()
            .filter(|m| group(&m.scenario.id).1 == name)
            .map(|m| scene(&all, m, sheet))
            .collect();
        let _ = write!(
            html,
            r#"<section><h2>{}</h2><div class="scenes">{scenes}</div></section>"#,
            escape(name)
        );
    }
    html
}
