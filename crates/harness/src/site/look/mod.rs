//! The look every page shares (`site.css`) and its charts (docs/site.md). The
//! words and last numbers of a chart stand in the page; its points go into one
//! JSON block that `site.js` draws, for the period and the scale the reader chose.
use super::{Result, game, pages::layout::show, scale};
use crate::ci_report::format::escape;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

/// The files beside the pages.
pub(crate) const FILES: [(&str, &[u8]); 3] = [
    ("site.css", include_bytes!("site.css")),
    ("site.js", include_bytes!("site.js")),
    ("face.js", include_bytes!("face.js")),
];

/// The heading letters of the game, free under the licence beside them: copied
/// from the repository, so that no font is part of the harness itself.
pub(crate) const LETTERS: [(&str, &str); 2] = [
    ("cinzel.ttf", "web/fonts/cinzel.ttf"),
    ("cinzel-licence.txt", "web/fonts/FONT-LICENSE.txt"),
];

pub(crate) fn letters(root: &Path, out: &Path) -> Result<()> {
    for (file, from) in LETTERS {
        fs::copy(root.join(from), out.join(file))?;
    }
    Ok(())
}

pub(crate) fn write(out: &Path) -> Result<()> {
    for (file, text) in FILES {
        fs::write(out.join(file), text)?;
    }
    Ok(())
}

/// One moment that charts share: when, on which place (its number in
/// [`Sheet::places`]), at which commit, and the units alive.
#[derive(Clone, Default)]
pub(crate) struct Run {
    pub(crate) at: String,
    pub(crate) place: Option<usize>,
    pub(crate) sha: String,
    pub(crate) units: Option<f64>,
    /// The starting list it was played from, if its report names it.
    pub(crate) start: String,
    /// How its instructions were counted ([`game::way`]).
    pub(crate) way: Option<u64>,
    /// More words for the tip.
    pub(crate) note: String,
}

/// What a chart shows and says.
#[derive(Default)]
pub(crate) struct Graph<'a> {
    pub(crate) id: String,
    pub(crate) name: &'a str,
    /// The name in the code, in small under the plain one.
    pub(crate) technical: &'a str,
    pub(crate) unit: &'a str,
    /// `lower` or `higher` is better; anything else has no better side.
    pub(crate) better: Option<&'a str>,
    /// The name of the runs its values belong to.
    pub(crate) runs: &'a str,
    pub(crate) lines: Vec<(String, Vec<Option<f64>>)>,
    /// Per mille, shown in percent.
    pub(crate) share: bool,
    /// Whether dividing it by the units alive says something.
    pub(crate) per_unit: bool,
    /// Its movement says nothing by itself, so none stands beside it.
    pub(crate) quiet: bool,
    /// A count of instructions: its line also breaks where the way of counting changes.
    pub(crate) counted: bool,
}

/// The charts of one page and the block that holds their points.
#[derive(Default)]
pub(crate) struct Sheet {
    pub(crate) places: Vec<String>,
    runs: BTreeMap<String, Vec<Run>>,
    graphs: serde_json::Map<String, Value>,
}

/// Four significant digits are more than a chart shows.
fn round(value: f64) -> f64 {
    format!("{value:.4e}").parse().unwrap_or(value)
}

/// The points of a line that belong to a place, for [`scale`]; none when a run has no place.
pub(crate) fn points(runs: &[Run], values: &[Option<f64>], per_unit: bool) -> Vec<scale::Point> {
    runs.iter()
        .zip(values)
        .filter_map(|(run, value)| {
            let by = if per_unit { run.units? } else { 1.0 };
            (by > 0.0).then_some(scale::Point {
                at: crate::perf_comment::epoch_seconds(&run.at)?,
                place: run.place?,
                value: (*value)? / by,
            })
        })
        .collect()
}

/// The visit of each run ([`game::visits`]): a line breaks between two.
pub(crate) fn visits(runs: &[Run], counted: bool) -> Vec<usize> {
    let way = |run: &Run| run.way.filter(|_| counted);
    game::visits(runs.iter().map(|run| game::Played {
        map: run.place,
        start: &run.start,
        units: run.units,
        way: way(run),
    }))
}

fn factors(points: &[scale::Point], places: usize) -> Value {
    let Some(factors) = scale::factors(points) else {
        return Value::Null;
    };
    (0..places)
        .map(|place| {
            factors
                .get(&place)
                .map_or(Value::Null, |f| json!([round(f.by), f.group]))
        })
        .collect()
}

impl Sheet {
    pub(crate) fn new(places: Vec<String>) -> Self {
        Self {
            places,
            ..Self::default()
        }
    }

    pub(crate) fn runs(&mut self, name: &str, runs: Vec<Run>) {
        self.runs.insert(name.to_owned(), runs);
    }

    /// A chart as a figure; its points join the block of the page.
    pub(crate) fn figure(&mut self, graph: Graph) -> String {
        let runs = self.runs.get(graph.runs).map_or(&[][..], Vec::as_slice);
        let first = graph.lines.first().map_or(&[][..], |l| l.1.as_slice());
        let last = first.iter().rev().flatten().next().copied();
        let whole = points(runs, first, false);
        let places = self.places.len();
        let lines: Vec<Value> = graph
            .lines
            .iter()
            .map(|(label, values)| {
                let values: Vec<Option<f64>> = values.iter().map(|v| v.map(round)).collect();
                json!({"n": label, "v": values})
            })
            .collect();
        // Too small to scale as measured is too small to scale divided.
        let per_unit = if graph.per_unit && scale::factors(&whole).is_some() {
            factors(&points(runs, first, true), places)
        } else {
            Value::Null
        };
        let value = json!({
            "r": graph.runs, "l": lines, "b": graph.better, "u": graph.unit,
            "s": graph.share, "d": graph.per_unit, "q": graph.quiet, "c": graph.counted,
            "f": factors(&whole, places), "g": per_unit,
        });
        self.graphs.insert(graph.id.clone(), value);
        let path = if graph.share { "_permille" } else { "" };
        let one = graph.lines.len() == 1;
        let mut html = format!(
            r#"<figure class="graph" id="{}" tabindex="0" aria-label="{}"><figcaption><div><h3>{}</h3>"#,
            escape(&graph.id),
            escape(graph.name),
            escape(graph.name)
        );
        if !graph.technical.is_empty() && !graph.technical.eq_ignore_ascii_case(graph.name) {
            let _ = write!(html, "<small>{}</small>", escape(graph.technical));
        }
        html.push_str("</div>");
        if one {
            let unit = if graph.unit.is_empty() {
                String::new()
            } else {
                format!(" <small>{}</small>", escape(graph.unit))
            };
            let _ = write!(
                html,
                r#"<div class="now"><b>{}</b>{unit}<small class="moved"></small></div>"#,
                show(last, path)
            );
        }
        html.push_str(r#"</figcaption><div class="plot"></div>"#);
        html.push_str(r#"<small class="remark"></small>"#);
        if !one {
            html.push_str(r#"<ul class="series"></ul>"#);
        }
        html.push_str("</figure>");
        html
    }

    /// The block with every chart's points; `pulls` names the pull request of a commit.
    pub(crate) fn block(&self, pulls: &BTreeMap<String, (u64, String)>) -> String {
        let mut named: BTreeMap<&str, Value> = BTreeMap::new();
        let mut runs = serde_json::Map::new();
        for (name, list) in &self.runs {
            let rows: Vec<Value> = list
                .iter()
                .zip(visits(list, false))
                .map(|(run, visit)| {
                    if let Some((number, title)) = pulls.get(&run.sha) {
                        named.insert(&run.sha, json!([number, title]));
                    }
                    json!([
                        run.at, run.place, run.sha, run.units, run.note, visit, run.way
                    ])
                })
                .collect();
            runs.insert(name.clone(), rows.into());
        }
        let block = json!({
            "places": self.places, "runs": runs, "pulls": named, "graphs": self.graphs,
        });
        // `<` never stands in the block, so no title can end it.
        format!(
            r#"<script type="application/json" id="points">{}</script>"#,
            block.to_string().replace('<', "\\u003c")
        )
    }
}

/// The controls above the charts. Without `places` there is nothing to bring to one scale.
pub(crate) fn settings(places: bool) -> String {
    let mut html = String::from(
        r#"<form class="settings" aria-label="How the charts are drawn"><fieldset><legend>Period</legend>"#,
    );
    for (value, label) in [("7", "Week"), ("30", "Month"), ("0", "All")] {
        let checked = if value == "0" { " checked" } else { "" };
        let _ = write!(
            html,
            r#"<label><input type="radio" name="period" value="{value}"{checked}><span>{label}</span></label>"#
        );
    }
    html.push_str("</fieldset>");
    if places {
        html.push_str(r#"<label class="switch"><input type="checkbox" name="scale">Same scale for all places</label><label class="switch"><input type="checkbox" name="unit">Per 1,000 units</label>"#);
    }
    html.push_str("</form>");
    html
}

/// What the switch does, in the page.
pub(crate) const SCALE_NOTE: &str = "The nightly game changes place almost every day, and each place costs something else. \"Same scale for all places\" gives each place one factor, taken from places played right after each other and from places played again, so that the line goes on through a change of place. It is a rough guide: read the direction, not the exact percent. The numbers are then those of the latest place. Without it, the line breaks where the place or the size of the game changes. A line of instructions always breaks on 27 December, when the 20 counted ticks were spread over 210 instead of lying side by side. The percent beside a number always compares games on the latest place only.";
