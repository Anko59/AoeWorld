//! The runs as numbers: per figure the watched and the unwatched mean, how far runs from the same
//! start lie apart, the gap, and whether it is more than chance. `fidelity.json` is what the
//! site's page reads (docs/site.md).
use super::moments::Moment;
use super::play::{Ends, Run};
use super::scenarios::{Figure, SCENARIOS};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct Spread {
    pub mean: f64,
    /// Standard deviation between runs from the same start; none with one run a start.
    pub spread: Option<f64>,
}

#[derive(Debug, Serialize)]
pub(super) struct Compared {
    pub id: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub main: bool,
    pub watched: Spread,
    pub unwatched: Spread,
    pub gap_percent: Option<f64>,
    /// Whether the gap is more than chance; none where chance cannot be told.
    pub real: Option<bool>,
    pub draws: usize,
    /// Exact paired observations contributing to the mean. Equal counts
    /// alone can hide a conditional time moving to an easier start.
    coverage: Vec<(usize, u64)>,
    pub draw_band: Option<f64>,
}

/// Of one unit in one tick.
#[derive(Debug, Serialize)]
pub(super) struct Work {
    pub instructions: Option<f64>,
    pub cpu_ns: f64,
}

#[derive(Debug, Serialize)]
pub(super) struct Price {
    pub watched: Work,
    pub unwatched: Work,
}

/// Where the men stood after one watched and one unwatched run of one public moment.
#[derive(Debug, Serialize)]
struct Stood {
    size: (i32, i32),
    ground: String,
    watched: Ends,
    unwatched: Ends,
}

#[derive(Debug, Serialize)]
struct Played {
    watched: bool,
    figures: BTreeMap<String, f64>,
    ticks: u64,
    unit_ticks: u64,
}

#[derive(Debug, Serialize)]
pub(super) struct Row {
    pub starts: usize,
    pub kind: &'static str,
    pub night: String,
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub figures: Vec<Compared>,
    pub price: Price,
    #[serde(skip_serializing_if = "Option::is_none")]
    ends: Option<Stood>,
    runs: Vec<Played>,
    /// The moments played, for the table a person reads.
    #[serde(skip)]
    pub moments: Vec<String>,
}

fn mean(values: impl ExactSizeIterator<Item = f64>) -> f64 {
    let count = values.len().max(1) as f64;
    values.sum::<f64>() / count
}

/// The variance of `values` around the mean of their own moment.
fn within(values: &[(usize, f64)]) -> Option<f64> {
    let mut moments: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    for &(moment, value) in values {
        moments.entry(moment).or_default().push(value);
    }
    let free = values.len().checked_sub(moments.len()).filter(|&n| n > 0)?;
    let around = |here: &Vec<f64>| {
        let middle = mean(here.iter().copied());
        here.iter().map(|v| (v - middle).powi(2)).sum::<f64>()
    };
    Some(moments.values().map(around).sum::<f64>() / free as f64)
}

/// `figure` over `pairs` of a watched and an unwatched run from the same start. A pair of which
/// one run has no such figure is left out.
pub(super) fn compare(figure: &Figure, pairs: &[(&Run, &Run)]) -> Option<Compared> {
    let both: Vec<[(usize, f64); 2]> = pairs
        .iter()
        .filter_map(|(watched, unwatched)| {
            let of = |run: &Run| Some((run.moment, *run.figures.get(figure.id)?));
            Some([of(watched)?, of(unwatched)?])
        })
        .collect();
    if both.is_empty() {
        return None;
    }
    let [watched, unwatched] = [0, 1].map(|way| {
        let values: Vec<_> = both.iter().map(|pair| pair[way]).collect();
        let of = Spread {
            mean: mean(values.iter().map(|&(_, value)| value)),
            spread: within(&values).map(f64::sqrt),
        };
        (of, within(&values))
    });
    let gap = unwatched.0.mean - watched.0.mean;
    // Two standard errors of the difference of two means.
    let chance = watched
        .1
        .zip(unwatched.1)
        .map(|(a, b)| 2.0 * ((a + b) / both.len() as f64).sqrt());
    let (draws, draw_band) = band(&both, gap);
    let coverage = pairs
        .iter()
        .filter(|(a, b)| a.figures.contains_key(figure.id) && b.figures.contains_key(figure.id))
        .map(|(a, _)| (a.moment, a.nudge))
        .collect();
    Some(Compared {
        coverage,
        draws,
        draw_band,
        id: figure.id,
        label: figure.label,
        unit: figure.unit,
        main: figure.main,
        gap_percent: (watched.0.mean != 0.0).then(|| 100.0 * gap / watched.0.mean.abs()),
        real: chance.map(|chance| gap.abs() > chance.max(draw_band.unwrap_or_default()) + 1e-9),
        watched: watched.0,
        unwatched: unwatched.0,
    })
}

/// Cluster by draw, not by nudge. A missing conditional measurement
/// changes the weight of a draw in the pooled mean. Use that same weight
/// for its residual. Student critical values, rounded up by df range.
fn band(pairs: &[[(usize, f64); 2]], gap: f64) -> (usize, Option<f64>) {
    let mut residuals = BTreeMap::new();
    for &[(draw, a), (_, b)] in pairs {
        *residuals.entry(draw).or_insert(0.0) += b - a - gap;
    }
    let n = residuals.len();
    if n < 2 {
        return (n, None);
    }
    let critical = match n - 1 {
        1 => 12.707,
        2 => 4.303,
        3 => 3.183,
        4 => 2.777,
        5 => 2.571,
        6 => 2.447,
        7 => 2.365,
        8 => 2.307,
        9 => 2.263,
        10..=19 => 2.229,
        _ => 2.087,
    };
    let ss = residuals.values().map(|v| v * v).sum::<f64>();
    (
        n,
        Some(critical * (ss * n as f64 / (n - 1) as f64).sqrt() / pairs.len() as f64),
    )
}

/// The work of a unit in a tick over `runs`.
fn work(runs: &[&Run]) -> Work {
    let units = runs.iter().map(|run| run.unit_ticks).sum::<u64>().max(1) as f64;
    let instructions: Option<u64> = runs.iter().map(|run| run.instructions).sum();
    let time: u64 = runs.iter().map(|run| run.cpu_ns).sum();
    Work {
        instructions: instructions.map(|sum| (sum as f64 / units).round()),
        cpu_ns: (time as f64 / units * 10.0).round() / 10.0,
    }
}

/// One row per scenario played, in the order of `SCENARIOS`; `moments[scenario]` are those looked
/// for.
pub(super) fn rows(runs: &[Run], moments: &[Vec<Moment>]) -> Vec<Row> {
    let mut rows = Vec::new();
    for (number, scenario) in SCENARIOS.iter().enumerate() {
        let of = |watched: bool| {
            let mut runs: Vec<&Run> = runs
                .iter()
                .filter(|run| run.scenario == number && run.watched == watched)
                .collect();
            runs.sort_by_key(|run| (run.moment, run.nudge));
            runs
        };
        let (watched, unwatched) = (of(true), of(false));
        let pairs: Vec<(&Run, &Run)> = watched
            .iter()
            .copied()
            .zip(unwatched.iter().copied())
            .collect();
        if pairs.is_empty() {
            continue;
        }
        let shown = pairs
            .iter()
            .find_map(|&(a, b)| Some((a, b, moments[number].get(a.moment)?)))
            .filter(|_| moments[number].iter().all(|moment| moment.public));
        rows.push(Row {
            starts: pairs
                .iter()
                .map(|(r, _)| r.moment)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            id: scenario.id,
            kind: scenario.kind.group(),
            night: String::new(),
            name: scenario.name,
            what: scenario.what,
            figures: scenario
                .figures
                .iter()
                .filter_map(|figure| compare(figure, &pairs))
                .collect(),
            price: Price {
                watched: work(&watched),
                unwatched: work(&unwatched),
            },
            ends: shown.map(|(watched, unwatched, moment)| Stood {
                ground: watched.ground.clone(),
                size: (moment.place.width(), moment.place.height()),
                watched: watched.ends.clone(),
                unwatched: unwatched.ends.clone(),
            }),
            runs: watched
                .iter()
                .chain(&unwatched)
                .map(|run| Played {
                    watched: run.watched,
                    figures: run.figures.clone(),
                    ticks: run.ticks,
                    unit_ticks: run.unit_ticks,
                })
                .collect(),
            moments: moments[number].iter().map(Moment::told).collect(),
        });
    }
    rows
}

/// Pool every finished pair of the same kind. Index the distinct starts
/// again before estimating uncertainty, since each recipe starts at zero.
pub(super) fn by_kind(runs: &[Run], moments: &[Vec<Moment>], night: &str) -> Vec<Row> {
    let mut grouped: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for run in runs {
        grouped
            .entry(SCENARIOS[run.scenario].kind.group())
            .or_default()
            .push(run);
    }
    let mut output = Vec::new();
    for (kind, mut members) in grouped {
        members.sort_by_key(|r| (r.scenario, r.moment, r.nudge, !r.watched));
        let mut draws = BTreeMap::new();
        let mut figures = BTreeMap::new();
        let mut told = Vec::new();
        let mut ends = None;
        let mut played = Vec::new();
        for r in members {
            let recipe = &SCENARIOS[r.scenario];
            let mut run = r.clone();
            let index = draws.len();
            run.moment = *draws.entry((r.scenario, r.moment)).or_insert(index);
            if let Some(m) = moments[r.scenario].get(r.moment)
                && r.watched
                && r.nudge == 0
            {
                if ends.is_none() && m.public {
                    ends = Some(Stood {
                        size: (m.place.width(), m.place.height()),
                        ground: r.ground.clone(),
                        watched: r.ends.clone(),
                        unwatched: Vec::new(),
                    });
                }
                told.push(format!("{} {}", recipe.id, m.told()));
            }
            for f in recipe.figures {
                let current = figures.entry(f.id).or_insert(f);
                if f.main {
                    *current = f;
                }
            }
            played.push(run);
        }
        let pairs: Vec<_> = played
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[a, b]| (a, b))
            .collect();
        if let Some(shown) = &mut ends {
            shown.unwatched = pairs[0].1.ends.clone();
        }
        if moments.iter().flatten().any(|m| !m.public) {
            ends = None;
        }
        let price = Price {
            watched: work(&pairs.iter().map(|p| p.0).collect::<Vec<_>>()),
            unwatched: work(&pairs.iter().map(|p| p.1).collect::<Vec<_>>()),
        };
        let mut figures: Vec<_> = figures
            .into_values()
            .filter_map(|f| compare(f, &pairs))
            .collect();
        for f in &mut figures {
            if kind == "battle" {
                match f.id {
                    "won_large" => f.label = "The larger force wins",
                    "lost_large" => {
                        (f.label, f.unit) = ("Lost by the larger force", "% of its units")
                    }
                    "lost_small" => {
                        (f.label, f.unit) = ("Lost by the smaller force", "% of its units")
                    }
                    "length" => f.label = "From the first loss to the last",
                    "undecided" => f.label = "Neither force is beaten",
                    "first_loss" => f.label = "First loss after",
                    "fought_large" => {
                        (f.label, f.unit) = ("Of the larger force took part", "% of its units")
                    }
                    "fought_small" => {
                        (f.label, f.unit) = ("Of the smaller force took part", "% of its units")
                    }
                    _ => {}
                }
            }
            if f.draw_band.is_none() {
                f.real = None;
            }
        }
        let (name, what) = match kind {
            "uphill" | "reinforced" | "combined" | "trade" => {
                let recipe = &SCENARIOS[played[0].scenario];
                (recipe.name, recipe.what)
            }
            "town" => ("Towns", "Stewards and workers in towns of different sizes."),
            "raid" => (
                "Raids",
                "Working towns under attack, including shelter and repairs.",
            ),
            "battle" => (
                "Battles",
                "Armies and fleets in contact, including mixed forces at towers.",
            ),
            "march" => (
                "Marches",
                "Moving armies on open routes and through narrow passages.",
            ),
            "siege" => ("Sieges", "Fortified towns and contested frontiers."),
            "relief" => ("Relief", "Castles awaiting reinforcements."),
            "landing" => (
                "Landings",
                "Transports attacking defended shores, including staged expeditions.",
            ),
            "fishing" => ("Fishing", "Working boats around a Dock."),
            _ => (
                "Whole games",
                "All realms play on from different moments of the night.",
            ),
        };
        output.push(Row {
            starts: draws.len(),
            id: kind,
            kind,
            night: night.to_owned(),
            name,
            what,
            figures,
            price,
            ends,
            runs: played
                .into_iter()
                .map(|run| Played {
                    watched: run.watched,
                    figures: run.figures,
                    ticks: run.ticks,
                    unit_ticks: run.unit_ticks,
                })
                .collect(),
            moments: told,
        });
    }
    output
}

/// The table a person reads.
pub(super) fn table(rows: &[Row]) -> String {
    let mut out = String::new();
    for row in rows {
        let (watched, unwatched) = (&row.price.watched, &row.price.unwatched);
        let (a, b, of) = match (watched.instructions, unwatched.instructions) {
            (Some(a), Some(b)) => (a, b, "instructions"),
            _ => (watched.cpu_ns, unwatched.cpu_ns, "ns of a core"),
        };
        let _ = writeln!(
            out,
            "\n## {} {} ({} runs each way)\n",
            row.id,
            row.name,
            row.runs.len() / 2
        );
        for moment in &row.moments {
            let _ = writeln!(out, "- {moment}");
        }
        let _ = writeln!(
            out,
            "\nA unit costs {a:.0} {of} a tick watched, {b:.0} unwatched: {:.1} times less.\n\n| Figure | Watched | Unwatched | Gap | Spread of the watched | Draws | 95% half-width | More than chance |\n|---|---:|---:|---:|---:|---:|---:|---|",
            a / b.max(1e-9)
        );
        for figure in &row.figures {
            let bold = if figure.main { "**" } else { "" };
            let gap = figure
                .gap_percent
                .map_or("-".to_owned(), |gap| format!("{gap:+.1}%"));
            let spread = figure
                .watched
                .spread
                .map_or("-".to_owned(), |spread| format!("{spread:.1}"));
            let _ = writeln!(
                out,
                "| {bold}{}{bold} ({}) | {:.1} | {:.1} | {gap} | {spread} | {} | {} | {} |",
                figure.label,
                figure.unit,
                figure.watched.mean,
                figure.unwatched.mean,
                figure.draws,
                figure
                    .draw_band
                    .map_or_else(|| "-".into(), |v| format!("{v:.2}")),
                match figure.real {
                    Some(true) => "yes",
                    Some(false) => "no",
                    None => "-",
                },
            );
        }
    }
    out
}
