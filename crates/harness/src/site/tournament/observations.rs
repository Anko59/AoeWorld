//! Each game gets one vote, regardless of length, map or how many realms survived.
//! Only known numeric rows reach the site. No worker files or raw diagnostic labels.
use super::read::Game;
use crate::game_score::pr::numbers;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Values = BTreeMap<String, f64>;

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Observation {
    pub(super) id: String,
    engine: String,
    map: String,
    ais: Vec<String>,
    size: usize,
    ticks: u64,
    rows: Values,
    reference: Values,
    phase_us: Values,
}

impl Observation {
    pub(super) fn matches(&self, game: &Game) -> bool {
        self.ticks > 0
            && game.engine.as_ref() == Some(&self.engine)
            && game.map.name == self.map
            && game.seats == self.ais
            && game.seats.len() == self.size
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Trends {
    labels: BTreeMap<&'static str, &'static str>,
    versions: Vec<Version>,
}

#[derive(Debug, Serialize)]
struct Version {
    engine: String,
    size: usize,
    games: usize,
    maps: usize,
    latest: String,
    rows: BTreeMap<&'static str, Spread>,
    reference: BTreeMap<&'static str, Spread>,
}

/// Number of measurements, extremes, quartiles and median. Missing rows stay missing.
#[derive(Debug, Serialize)]
struct Spread {
    n: usize,
    q: [f64; 5],
}

fn spread(values: impl Iterator<Item = f64>) -> Option<Spread> {
    let mut values: Vec<_> = values.filter(|v| v.is_finite() && *v >= 0.0).collect();
    if values.is_empty() {
        return None;
    }
    values.sort_unstable_by(f64::total_cmp);
    let n = values.len();
    let q = std::array::from_fn(|i| {
        let rank = (n - 1) * i;
        let lo = values[rank / 4];
        let hi = values[rank.div_ceil(4)];
        lo + (hi - lo) * (rank % 4) as f64 / 4.0
    });
    Some(Spread { n, q })
}

const PHASES: [&str; 8] = [
    "movement",
    "ai_seats",
    "combat",
    "gathering",
    "construction",
    "orders",
    "search",
    "stewards",
];

pub(super) fn trends(games: &[Game]) -> Trends {
    let mut groups = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for game in games {
        let (Some(engine), Some(sample)) = (&game.engine, &game.observation) else {
            continue;
        };
        if engine.len() != 40
            || !engine.bytes().all(|b| b.is_ascii_hexdigit())
            || game.purpose != "league"
            || !game.failed.is_empty()
            || game.from_minute.unwrap_or_default() != 0.0
            || !game.seats.iter().any(|s| s == "reference")
            || !ids.insert(&game.id)
        {
            continue;
        }
        groups
            .entry((engine, game.seats.len()))
            .or_insert_with(Vec::new)
            .push((game, sample));
    }
    let mut labels = BTreeMap::new();
    let mut versions = Vec::new();
    for ((engine, size), group) in groups {
        let mut rows = BTreeMap::new();
        let mut reference = BTreeMap::new();
        for (path, label) in numbers::labels() {
            if let Some(s) = spread(group.iter().filter_map(|(_, o)| o.rows.get(path).copied())) {
                rows.insert(path, s);
                labels.insert(path, label);
            }
            if let Some(s) = spread(
                group
                    .iter()
                    .filter_map(|(_, o)| o.reference.get(path).copied()),
            ) {
                reference.insert(path, s);
                labels.insert(path, label);
            }
        }
        // Phase clocks overlap. Convert each game's total to microseconds per tick before grouping.
        for phase in PHASES {
            if let Some(s) = spread(
                group
                    .iter()
                    .filter_map(|(_, o)| Some(*o.phase_us.get(phase)? / o.ticks as f64)),
            ) {
                rows.insert(phase, s);
            }
        }
        if let Some(minutes) = spread(group.iter().filter_map(|(g, _)| g.game_minutes)) {
            rows.insert("minutes", minutes);
        }
        versions.push(Version {
            engine: engine.clone(),
            size,
            games: group.len(),
            maps: group
                .iter()
                .map(|(game, _)| &game.map.name)
                .collect::<BTreeSet<_>>()
                .len(),
            latest: group
                .iter()
                .map(|(game, _)| game.finished.as_str())
                .max()
                .unwrap_or_default()
                .into(),
            rows,
            reference,
        });
    }
    versions.sort_by(|a, b| b.latest.cmp(&a.latest));
    Trends { labels, versions }
}
