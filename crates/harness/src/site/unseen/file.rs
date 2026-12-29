//! The runner's file (`make fidelity`, format in docs/site.md) turned into rows.
//! Where men stand is counted into a coarse grid here, so neither the corner of
//! the scene on its map nor any exact place is stored or published.
use super::{CELLS, Figure, Places, Price, Scenario, Side};
use crate::site::store::Row;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The name of the artifact that carries [`FILE`], and of nothing else.
pub(crate) const ARTIFACT: &str = "fidelity";
pub(crate) const FILE: &str = "fidelity.json";
const SCHEMA: u64 = 1;

#[derive(Deserialize)]
struct Spread {
    mean: f64,
    spread: Option<f64>,
}

#[derive(Deserialize)]
struct Compared {
    id: String,
    label: String,
    #[serde(default)]
    unit: String,
    #[serde(default)]
    main: bool,
    watched: Spread,
    unwatched: Spread,
    gap_percent: Option<f64>,
    real: Option<bool>,
}

#[derive(Deserialize)]
struct Work {
    instructions: Option<f64>,
    cpu_ns: Option<f64>,
}

#[derive(Deserialize)]
struct Prices {
    watched: Work,
    unwatched: Work,
}

/// One man: x, y and his side, a number or a name.
type Man = (f64, f64, Value);

#[derive(Deserialize)]
struct Ends {
    #[serde(default)]
    from: (f64, f64),
    size: (f64, f64),
    #[serde(default)]
    ground: String,
    #[serde(default)]
    watched: Vec<Man>,
    #[serde(default)]
    unwatched: Vec<Man>,
}

#[derive(Deserialize)]
struct Run {
    watched: bool,
    #[serde(default)]
    figures: BTreeMap<String, f64>,
    ticks: Option<f64>,
    unit_ticks: Option<f64>,
}

#[derive(Deserialize)]
struct Played {
    #[serde(default)]
    starts: u64,
    id: String,
    name: String,
    #[serde(default)]
    what: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    night: String,
    figures: Vec<Compared>,
    price: Option<Prices>,
    ends: Option<Ends>,
    #[serde(default)]
    runs: Vec<Run>,
}

impl Compared {
    fn figure(self, runs: &[Run]) -> Figure {
        let of = |watched: bool, mean: f64| {
            let each: Vec<f64> = runs
                .iter()
                .filter(|r| r.watched == watched)
                .filter_map(|r| r.figures.get(&self.id).copied())
                .collect();
            if each.is_empty() { vec![mean] } else { each }
        };
        let mean = self.watched.mean;
        Figure {
            watched: of(true, mean),
            unwatched: of(false, self.unwatched.mean),
            means: [mean, self.unwatched.mean],
            spread_pct: self
                .watched
                .spread
                .filter(|_| mean != 0.0)
                .map(|s| 100.0 * s / mean.abs()),
            gap_pct: self.gap_percent,
            beyond_chance: self.real,
            main: self.main,
            id: self.id,
            name: self.label,
            unit: self.unit,
        }
    }
}

impl Prices {
    /// Instructions where both ways were counted, else processor time.
    fn price(&self) -> Option<Price> {
        let of = |both: (Option<f64>, Option<f64>), counted: bool| {
            Some(Price {
                watched: both.0?,
                unwatched: both.1?,
                counted,
            })
        };
        let (a, b) = (&self.watched, &self.unwatched);
        of((a.instructions, b.instructions), true).or_else(|| of((a.cpu_ns, b.cpu_ns), false))
    }
}

/// `1` is `side 1`; a name is itself.
fn side_name(side: &Value) -> String {
    side.as_str()
        .map_or_else(|| format!("side {side}"), str::to_owned)
}

impl Ends {
    /// The men of both ways, counted on one grid whose longer edge has [`CELLS`] cells.
    fn places(&self) -> Option<Places> {
        let (width, height) = self.size;
        let edge = width.max(height) / CELLS as f64;
        if width.min(height) <= 0.0 || !edge.is_finite() {
            return None;
        }
        let cells = |length: f64| ((length / edge).ceil() as usize).clamp(1, CELLS);
        let (columns, rows) = (cells(width), cells(height));
        let count = |men: &[Man]| {
            let mut sides: BTreeMap<String, Vec<u32>> = BTreeMap::new();
            for (x, y, side) in men {
                // One who left the scene stands at its edge.
                let column = (((x - self.from.0) / edge).max(0.0) as usize).min(columns - 1);
                let row = (((y - self.from.1) / edge).max(0.0) as usize).min(rows - 1);
                let cells = sides
                    .entry(side_name(side))
                    .or_insert_with(|| vec![0; columns * rows]);
                cells[row * columns + column] += 1;
            }
            sides
                .into_iter()
                .map(|(side, cells)| Side { side, cells })
                .collect()
        };
        let ground = if self.ground.len() == columns * rows
            && self.ground.bytes().all(|c| b"gwfrs".contains(&c))
        {
            self.ground.clone()
        } else {
            String::new()
        };
        Some(Places {
            ground,
            columns,
            rows,
            watched: count(&self.watched),
            unwatched: count(&self.unwatched),
        })
    }
}

impl Played {
    fn scenario(self, tick_hz: f64) -> Scenario {
        let watched: Vec<&Run> = self.runs.iter().filter(|r| r.watched).collect();
        let sum = |of: fn(&Run) -> Option<f64>| watched.iter().filter_map(|r| of(r)).sum::<f64>();
        let (ticks, unit_ticks) = (sum(|r| r.ticks), sum(|r| r.unit_ticks));
        let played = ticks > 0.0 && tick_hz > 0.0;
        Scenario {
            runs: watched.len() as u64,
            starts: self.starts,
            game_minutes: played.then(|| {
                let minutes = ticks / watched.len() as f64 / tick_hz / 60.0;
                (minutes * 10.0).round() / 10.0
            }),
            units: (played && unit_ticks > 0.0).then(|| (unit_ticks / ticks).round() as u64),
            price: self.price.as_ref().and_then(Prices::price),
            places: self.ends.as_ref().and_then(Ends::places),
            figures: self
                .figures
                .into_iter()
                .map(|f| f.figure(&self.runs))
                .collect(),
            id: self.id,
            name: self.name,
            what: self.what,
            kind: if super::activity(&self.kind).is_some() {
                self.kind
            } else {
                String::new()
            },
            night: if self.night.len() == 10
                && self.night.bytes().enumerate().all(|(i, b)| {
                    if matches!(i, 4 | 7) {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                }) {
                self.night
            } else {
                String::new()
            },
        }
    }
}

/// The rows of one file; a scenario that cannot be shown is said and left out.
pub(crate) fn rows(file: &Value) -> Vec<Row> {
    let text = |field: &str| file.get(field).and_then(Value::as_str).unwrap_or("");
    let sha: String = text("revision").chars().take(8).collect();
    let when = crate::perf_comment::epoch_seconds(text("when"));
    let (Some(when), Some(SCHEMA), 8, true) = (
        when,
        file.get("schema").and_then(Value::as_u64),
        sha.len(),
        sha.chars().all(|c| c.is_ascii_hexdigit()),
    ) else {
        eprintln!("site: {FILE} is of another schema or names no time or revision; skipped");
        return vec![];
    };
    let tick_hz = file.get("tick_hz").and_then(Value::as_f64).unwrap_or(0.0);
    file.get("scenarios")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|value| {
            let scenario = match serde_json::from_value::<Played>(value.clone()) {
                Ok(played) => played.scenario(tick_hz),
                Err(error) => {
                    eprintln!("site: a scenario of {FILE} does not read: {error}");
                    return None;
                }
            };
            if let Some(problem) = scenario.problem() {
                eprintln!("site: scenario {:.20} left out: {problem}", scenario.id);
                return None;
            }
            json!({
                "id": format!("{sha}|{}", scenario.id),
                "when": crate::ci_report::calendar::iso(when),
                "sha": sha,
                "scenario": scenario,
            })
            .as_object()
            .cloned()
        })
        .collect()
}
