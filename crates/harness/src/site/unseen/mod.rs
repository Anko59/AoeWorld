//! What simplified play of unseen land costs (#2578): each scenario played many
//! times watched, in full, and many times unwatched, from the same starts. The
//! runner (`make fidelity`) measures and judges; its file becomes one row per
//! revision and scenario ([`file`]), and [`page`] shows them. Only the fields
//! below are kept.
mod file;
pub(crate) mod page;
mod pictures;
#[cfg(test)]
mod tests;

use super::store::Row;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) use file::{ARTIFACT, FILE, rows};

const FIGURES: usize = 40;
const RUNS: usize = 200;
const SIDES: usize = 4;
/// The finest grid: men are counted per cell, so no place of a real map can be read from it.
const CELLS: usize = 24;
const TEXT: usize = 200;

/// One thing compared.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Figure {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) unit: String,
    /// One of the few its scenario is judged by.
    pub(crate) main: bool,
    /// One number per run that has one: men who never arrive have no arrival time.
    pub(crate) watched: Vec<f64>,
    pub(crate) unwatched: Vec<f64>,
    /// The runner's means, watched then unwatched, over the pairs of runs where
    /// both have a number. The gap is between these, not between the runs above.
    pub(crate) means: [f64; 2],
    /// Unwatched against watched, in percent of the watched mean; none where that is 0.
    pub(crate) gap_pct: Option<f64>,
    /// How far watched runs of the same start lie from each other, in percent of the mean.
    pub(crate) spread_pct: Option<f64>,
    /// The gap is larger than chance; none when too few runs were played to say.
    pub(crate) beyond_chance: Option<bool>,
}

/// The work of one unit in one tick.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Price {
    pub(crate) watched: f64,
    pub(crate) unwatched: f64,
    /// Counted instructions; else nanoseconds of processor time.
    pub(crate) counted: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Side {
    pub(crate) side: String,
    /// Men per cell, row by row from the top.
    pub(crate) cells: Vec<u32>,
}

/// Where the men stand at the end, counted in a coarse grid.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Places {
    pub(crate) ground: String,
    pub(crate) columns: usize,
    pub(crate) rows: usize,
    pub(crate) watched: Vec<Side>,
    pub(crate) unwatched: Vec<Side>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Scenario {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) what: String,
    pub(crate) kind: String,
    pub(crate) night: String,
    /// Runs each way.
    pub(crate) runs: u64,
    pub(crate) starts: u64,
    pub(crate) game_minutes: Option<f64>,
    pub(crate) units: Option<u64>,
    pub(crate) figures: Vec<Figure>,
    pub(crate) price: Option<Price>,
    pub(crate) places: Option<Places>,
}

/// A scenario as measured at one revision.
#[derive(Clone, Debug)]
pub(crate) struct Measured {
    pub(crate) when: String,
    pub(crate) sha: String,
    pub(crate) scenario: Scenario,
}

fn short(text: &str) -> bool {
    text.chars().count() <= TEXT
}

impl Places {
    fn sound(&self) -> bool {
        let sides = |sides: &[Side]| {
            sides.len() <= SIDES
                && sides
                    .iter()
                    .all(|s| short(&s.side) && s.cells.len() == self.columns * self.rows)
        };
        (1..=CELLS).contains(&self.columns)
            && (1..=CELLS).contains(&self.rows)
            && sides(&self.watched)
            && sides(&self.unwatched)
    }
}

/// The nightly runner names the activity, the page groups related activities.
fn activity(kind: &str) -> Option<usize> {
    Some(match kind {
        "town" | "raid" => 0,
        "march" => 1,
        "battle" | "uphill" | "reinforced" | "combined" => 2,
        "siege" | "relief" => 3,
        "landing" | "fishing" | "trade" => 4,
        "whole" => 5,
        _ => return None,
    })
}

impl Scenario {
    /// Why this scenario cannot be shown.
    fn problem(&self) -> Option<&'static str> {
        let texts = [&self.id, &self.name, &self.what];
        if self.id.is_empty() || self.name.is_empty() || !texts.iter().all(|t| short(t)) {
            return Some("its id or name is missing, or a text is too long");
        }
        if self.figures.is_empty() || self.figures.len() > FIGURES {
            return Some("it has no figure or too many");
        }
        let figure = |f: &Figure| {
            !f.id.is_empty()
                && [&f.id, &f.name, &f.unit].iter().all(|t| short(t))
                && [&f.watched, &f.unwatched]
                    .iter()
                    .all(|runs| !runs.is_empty() && runs.len() <= RUNS)
        };
        if !self.figures.iter().all(figure) {
            return Some("a figure has no id, no runs or too many");
        }
        if !self.places.as_ref().is_none_or(Places::sound) {
            return Some("its grid of places is too fine or does not match its cells");
        }
        None
    }

    /// The figures it is judged by: the marked ones, else all.
    pub(crate) fn judged(&self) -> Vec<&Figure> {
        let marked: Vec<&Figure> = self.figures.iter().filter(|f| f.main).collect();
        if marked.is_empty() {
            self.figures.iter().collect()
        } else {
            marked
        }
    }

    /// The figure of its row: the largest gap beyond chance, else the largest.
    pub(crate) fn headline(&self) -> Option<&Figure> {
        self.judged().into_iter().max_by(|a, b| {
            let size = |f: &Figure| match f.gap_pct {
                Some(gap) => gap.abs(),
                None if f.means[0] != f.means[1] => f64::INFINITY,
                None => 0.0,
            };
            a.beyond_chance
                .cmp(&b.beyond_chance)
                .then(size(a).total_cmp(&size(b)))
        })
    }
}

/// `new` rows, and the `stored` ones they replace as the latest of their
/// scenario, cut down to what the chart over time needs.
pub(crate) fn with_older_slim(stored: &[Row], new: Vec<Row>) -> Vec<Row> {
    let keys: Vec<Option<&Value>> = new.iter().map(|r| r.get("id")).collect();
    let mut out: Vec<Row> = measured(stored)
        .into_iter()
        .zip(stored)
        .filter(|(old, row)| {
            !keys.contains(&row.get("id"))
                && old.scenario.places.is_some()
                && measured(&new)
                    .iter()
                    .any(|n| n.scenario.id == old.scenario.id && n.when > old.when)
        })
        .map(|(old, row)| {
            let mut scenario = old.scenario;
            scenario.places = None;
            for figure in &mut scenario.figures {
                let [watched, unwatched] = figure.means;
                (figure.watched, figure.unwatched) = (vec![watched], vec![unwatched]);
            }
            let mut row = row.clone();
            row.insert("scenario".into(), json!(scenario));
            row
        })
        .collect();
    out.extend(new);
    out
}

/// The stored rows, in their order; the collector wrote each from a [`Scenario`].
pub(crate) fn measured(rows: &[Row]) -> Vec<Measured> {
    rows.iter()
        .map(|row| Measured {
            when: super::game::text(row, "when").to_owned(),
            sha: super::game::text(row, "sha").to_owned(),
            scenario: row
                .get("scenario")
                .and_then(|s| serde_json::from_value(s.clone()).ok())
                .unwrap_or_default(),
        })
        .collect()
}
