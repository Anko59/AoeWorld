//! The latest scenes and how their gaps have changed.
use super::pictures::picture;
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
    ("e", "Towns"),
    ("m", "Marches"),
    ("f", "Fights"),
    ("b", "Sieges"),
    ("n", "Ships"),
    ("w", "Whole games"),
    ("t", "Looking away and back"),
    ("save", "Fights of a played game"),
];
/// The unit of a figure that is 1 for a run that was won and 0 for a lost one.
const WON: &str = "won";

/// The group of an id: its place in [`GROUPS`] and its name.
fn group(scenario: &Scenario) -> (usize, &'static str) {
    if let Some(index) = super::activity(&scenario.kind) {
        return (index, GROUPS[index].1);
    }
    let id = &scenario.id;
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
        (group(&m.scenario).0, m.scenario.units, numbers(id), id)
    });
    out
}

/// A visible error no larger than a tenth of the watched result is amber.
/// A real departure from a zero baseline has no relative gap and is red.
fn verdict(figure: &Figure) -> (u8, &'static str, &'static str) {
    match figure.beyond_chance {
        None => (0, "unknown", "Too few runs to judge"),
        Some(false) => (1, "same", "Same"),
        Some(true) if figure.gap_pct.is_some_and(|gap| gap.abs() <= 10.0) => {
            (2, "off", "A little off")
        }
        Some(true) => (3, "wrong", "Wrong"),
    }
}

fn bars(f: &Figure) -> String {
    let [a, b] = f.means;
    let high = if f.unit == WON {
        1.0
    } else {
        a.abs().max(b.abs())
    };
    let bar = |label: &str, mean: f64, runs: &[f64]| {
        let width = if high > 0.0 {
            mean.abs() / high * 100.0
        } else {
            0.0
        };
        let amount = if f.unit == WON {
            let won = runs.iter().filter(|v| **v > 0.5).count();
            if !runs.is_empty() && (mean - won as f64 / runs.len() as f64).abs() < 0.005 {
                format!("{won} of {}", runs.len())
            } else {
                format!("{}%", show(Some((mean * 1000.0).round() / 10.0), ""))
            }
        } else if mean.abs() >= 100.0 {
            show(Some(mean.round()), "")
        } else if mean.abs() >= 1.0 {
            show(Some((mean * 10.0).round() / 10.0), "")
        } else {
            show(Some(mean), "")
        };
        format!(
            r#"<span class="bar"><span>{label}</span><i><i style="width:{width:.2}%"></i></i><b>{amount}</b></span>"#
        )
    };
    let name = f.name.strip_suffix(" brought home").unwrap_or(&f.name);
    let unit = if f.unit == WON { "" } else { &f.unit };
    format!(
        r#"<span class="pair"><span class="measure">{} <small>{}</small></span>{}{}</span>"#,
        escape(name),
        escape(unit),
        bar("Watched", a, &f.watched),
        bar("Unseen", b, &f.unwatched)
    )
}

fn source(one: &Measured) -> String {
    if one.scenario.night.is_empty() {
        format!("Measured {}", one.when.get(..10).unwrap_or(""))
    } else {
        format!("Night of {}", one.scenario.night)
    }
}

fn row(one: &Measured) -> String {
    let scenario = &one.scenario;
    let Some(f) = scenario.headline() else {
        return String::new();
    };
    let (_, class, label) = verdict(f);
    format!(
        r#"<summary>{}<span class="name"><b>{}</b><small>{}</small></span>{}<span class="verdict {class}">{label}</span></summary>"#,
        picture(group(scenario).0),
        escape(&scenario.name),
        escape(&source(one)),
        bars(f)
    )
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
    for (at, kind) in places.ground.chars().enumerate() {
        let _ = write!(
            svg,
            r#"<rect class="land-{kind}" x="{}" y="{}" width="1" height="1"/>"#,
            at % places.columns,
            at / places.columns
        );
    }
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
        r#"<h3>Where the men stand at the end</h3><div class="maps">{}{}</div><p class="note">Each square marks where units stood at the end of one game. Bigger squares mean more units.</p><p class="key">Sides {key}</p>"#,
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
    let mut facts = Vec::new();
    if scenario.starts > 0 {
        facts.push(format!(
            "{} start{}",
            scenario.starts,
            if scenario.starts == 1 { "" } else { "s" }
        ));
    }
    if scenario.runs > 0 {
        facts.push(format!("{} runs each way", scenario.runs));
    }
    if let Some(units) = scenario.units {
        facts.push(format!("{} units", show(Some(units as f64), "")));
    }
    if let Some(minutes) = scenario.game_minutes {
        facts.push(format!("{} min", show(Some(minutes), "")));
    }
    if let Some(price) = scenario.price {
        if price.watched > 0.0 {
            facts.push(format!(
                "{:.0}% of watched cost",
                100.0 * price.unwatched / price.watched
            ));
        }
        let work = if price.counted {
            "instructions"
        } else {
            "nanoseconds of processor time"
        };
        facts.push(format!(
            "{} {work} per unit and tick watched, {} unseen",
            show(Some(price.watched.round()), ""),
            show(Some(price.unwatched.round()), "")
        ));
    }
    facts.push(format!(
        "{} · {}",
        one.when.get(..10).unwrap_or(""),
        one.sha
    ));
    let most = |runs: fn(&Figure) -> usize| scenario.figures.iter().map(runs).max().unwrap_or(0);
    let of = [most(|f| f.watched.len()), most(|f| f.unwatched.len())];
    let headline = scenario.headline();
    let mut figures = String::new();
    for f in &scenario.figures {
        if headline.is_some_and(|first| first.id == f.id) {
            continue;
        }
        let _ = write!(figures, "<div>{}{}</div>", bars(f), missing(f, of));
    }
    format!(
        r#"<details class="scene" id="{}">{}<div class="open"><p>{}{}</p><div class="measures">{figures}</div>{}{}<p class="note">{}</p></div></details>"#,
        escape(&scenario.id),
        row(one),
        escape(&scenario.what),
        headline.map(|f| missing(f, of)).unwrap_or_default(),
        over_time(all, scenario, sheet),
        scenario.places.as_ref().map(maps).unwrap_or_default(),
        escape(&facts.join(" · ")),
    )
}

fn tile(all: &[Measured], one: &Measured) -> String {
    let scene = &one.scenario;
    let Some(f) = scene.headline() else {
        return String::new();
    };
    let (level, class, label) = verdict(f);
    let previous = all
        .iter()
        .filter(|m| m.scenario.id == scene.id && m.when < one.when)
        .max_by_key(|m| &m.when)
        .and_then(|m| m.scenario.headline())
        .map(|f| verdict(f).0);
    let trend = match previous {
        Some(old) if old > 0 && level > 0 && old > level => " ↑",
        Some(old) if old > 0 && level > old => " ↓",
        _ => "",
    };
    let units = show(scene.units.map(|n| n as f64), "");
    let title = escape(&format!("{} · {label} · {}", scene.name, source(one)));
    format!(
        r##"<a class="{class}" href="#{}" title="{title}" aria-label="{title}, {units} units{trend}">{units}{trend}</a>"##,
        escape(&scene.id)
    )
}

/// The body of the page from the stored rows.
pub(crate) fn body(rows: &[Row], sheet: &mut Sheet) -> String {
    let all = measured(rows);
    let latest = latest(&all);
    let mut overview = String::new();
    let mut sections = String::new();
    let mut groups = Vec::new();
    for one in &latest {
        let kind = group(&one.scenario);
        if !groups.contains(&kind) {
            groups.push(kind);
        }
    }
    for (index, name) in groups {
        let members = latest.iter().filter(|m| group(&m.scenario).0 == index);
        let tiles: String = members.clone().map(|m| tile(&all, m)).collect();
        let _ = write!(
            overview,
            r#"<div class="kind">{}<b>{name}</b><div>{tiles}</div></div>"#,
            picture(index)
        );
        let scenes: String = members.map(|m| scene(&all, m, sheet)).collect();
        let _ = write!(
            sections,
            r#"<section><h2>{name}</h2><div class="scenes">{scenes}</div></section>"#
        );
    }
    format!(
        r#"<style>{STYLE}</style><section class="overview"><h2>Watched vs unseen · units per scene</h2>
    <div class="key"><b class="same">Same</b><b class="off">A little off</b><b class="wrong">Wrong</b><span>↑ Better · ↓ Worse</span></div>
    <div class="kinds">{overview}</div></section>{sections}"#
    )
}
