//! Families and coding agents: what the AIs of one style, and of one author,
//! have reached together.
use super::{
    read::{Candidate, Records},
    summary::SETTLED,
};
use crate::perf_comment::epoch_seconds;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const CURVE_POINTS: usize = 60;

#[derive(Debug, Serialize)]
pub(crate) struct Family {
    pub(crate) name: String,
    first_seen: String,
    written: usize,
    alive: usize,
    pub(crate) best: Option<f64>,
    best_ai: Option<String>,
    typical: Option<f64>,
    /// `[Unix seconds, best settled rating of the family]`.
    pub(crate) curve: Vec<(i64, f64)>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Agent {
    pub(crate) name: String,
    pub(crate) written: usize,
    pub(crate) alive: usize,
    /// It did not build, its program crashed, or it copied an existing AI before playing.
    pub(crate) unplayable: usize,
    pub(crate) rated: usize,
    pub(crate) best: Option<f64>,
    best_ai: Option<String>,
    pub(crate) typical: Option<f64>,
    /// Median of (rating minus its best parent's rating), over children whose parent is rated.
    pub(crate) gain: Option<f64>,
    pub(crate) gain_of: usize,
    pub(crate) tokens: Option<u64>,
    /// AIs whose tokens are known: `tokens` covers only these.
    tokens_of: usize,
    /// Settled ratings, for the spread.
    ratings: Vec<(String, f64)>,
}

fn median(values: &mut [f64]) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    match values.len() {
        0 => None,
        n if n % 2 == 1 => Some(values[middle]),
        _ => Some(f64::midpoint(values[middle - 1], values[middle])),
    }
}

fn alive(state: &str) -> bool {
    matches!(state, "active" | "champion")
}

/// Keep both ends of each chapter, even when the present season grows long.
pub(crate) fn thin<T: Copy>(points: &[T], records: &Records, at: impl Fn(&T) -> i64) -> Vec<T> {
    points
        .chunk_by(|a, b| chapter(records, at(a)) == chapter(records, at(b)))
        .flat_map(sample)
        .collect()
}

fn chapter(records: &Records, at: i64) -> usize {
    records.resets.partition_point(|r| r.0 <= at)
}

fn sample<T: Copy>(points: &[T]) -> Vec<T> {
    if points.len() <= CURVE_POINTS {
        return points.to_vec();
    }
    (0..CURVE_POINTS)
        .map(|i| points[i * (points.len() - 1) / (CURVE_POINTS - 1)])
        .collect()
}

pub(crate) struct Settled<'a>(pub(crate) HashMap<&'a str, f64>);

impl Settled<'_> {
    /// Settled ratings of `ids`, best first.
    fn of<'b>(&self, ids: impl Iterator<Item = &'b Candidate>) -> Vec<(String, f64)> {
        let mut rows: Vec<_> = ids
            .filter_map(|c| Some((c.id.clone(), *self.0.get(c.id.as_str())?)))
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        rows
    }
}

fn typical(rows: &[(String, f64)]) -> Option<f64> {
    median(&mut rows.iter().map(|row| row.1).collect::<Vec<_>>())
}

pub(crate) fn families(records: &Records, settled: &Settled) -> Vec<Family> {
    let mut groups: BTreeMap<&str, Vec<&Candidate>> = BTreeMap::new();
    for one in records.candidates.values() {
        groups.entry(&one.family).or_default().push(one);
    }
    let mut history: Vec<_> = records
        .history
        .iter()
        .filter(|row| row.games >= SETTLED)
        .filter_map(|row| Some((epoch_seconds(&row.time)?, row)))
        .collect();
    history.sort_by_key(|row| row.0);
    let mut out: Vec<Family> = groups
        .into_iter()
        .map(|(name, members)| {
            let ids: BTreeSet<&str> = members.iter().map(|c| c.id.as_str()).collect();
            let mut latest: HashMap<&str, f64> = HashMap::new();
            let mut curve: Vec<(i64, f64)> = Vec::new();
            for (at, row) in history.iter().filter(|(_, r)| ids.contains(r.id.as_str())) {
                if curve
                    .last()
                    .is_some_and(|last| chapter(records, last.0) != chapter(records, *at))
                {
                    latest.clear();
                }
                latest.insert(&row.id, row.rating);
                let best = latest.values().copied().fold(f64::MIN, f64::max);
                match curve.last_mut() {
                    Some(last) if last.0 == *at => last.1 = best,
                    _ => curve.push((*at, best)),
                }
            }
            let rows = settled.of(members.iter().copied());
            Family {
                name: name.to_owned(),
                first_seen: members
                    .iter()
                    .map(|c| c.created.clone())
                    .filter(|at| !at.is_empty())
                    .min()
                    .unwrap_or_default(),
                written: members.len(),
                alive: members.iter().filter(|c| alive(&c.state)).count(),
                best: rows.first().map(|row| row.1),
                best_ai: rows.first().map(|row| row.0.clone()),
                typical: typical(&rows),
                curve: thin(&curve, records, |p| p.0),
            }
        })
        .collect();
    // Oldest first: the page gives colours in this order, so a family keeps its colour.
    out.sort_by(|a, b| (&a.first_seen, &a.name).cmp(&(&b.first_seen, &b.name)));
    out
}

/// The coding agent that wrote an AI; none for the game's own AI.
pub(crate) fn agent(one: &Candidate) -> Option<String> {
    let author = one.author.as_ref()?;
    if one.kind == "reference" || author.model.is_empty() {
        return None;
    }
    Some(author.model.clone())
}

/// Tokens spent writing an AI, without the cached ones: those repeat what was already read.
pub(crate) fn tokens(one: &Candidate) -> Option<u64> {
    let author = one.author.as_ref()?;
    match (author.input_tokens, author.output_tokens) {
        (None, None) => None,
        (input, output) => Some(
            input
                .unwrap_or(0)
                .saturating_sub(author.cached_tokens.unwrap_or(0))
                + output.unwrap_or(0),
        ),
    }
}

pub(crate) fn agents(records: &Records, settled: &Settled) -> Vec<Agent> {
    // The tournament also retires AIs that worked, as near copies of a better one.
    let played: BTreeSet<&str> = records
        .games
        .iter()
        .flat_map(|game| game.seats.iter().map(String::as_str))
        .collect();
    let mut groups: BTreeMap<String, Vec<&Candidate>> = BTreeMap::new();
    for one in records.candidates.values() {
        // An AI still being written is nobody's result yet.
        if let Some(name) = agent(one).filter(|_| one.state != "building") {
            groups.entry(name).or_default().push(one);
        }
    }
    let mut out: Vec<Agent> = groups
        .into_iter()
        .map(|(name, written)| {
            let rows = settled.of(written.iter().copied());
            let mut gains: Vec<f64> = written
                .iter()
                .filter_map(|c| {
                    let own = settled.0.get(c.id.as_str())?;
                    let parent = c
                        .parents
                        .iter()
                        .filter_map(|id| settled.0.get(id.as_str()))
                        .copied()
                        .max_by(f64::total_cmp)?;
                    Some(own - parent)
                })
                .collect();
            let known: Vec<u64> = written.iter().filter_map(|c| tokens(c)).collect();
            Agent {
                name,
                written: written.len(),
                alive: written.iter().filter(|c| alive(&c.state)).count(),
                unplayable: written
                    .iter()
                    .filter(|c| match c.state.as_str() {
                        // Its program may only have crashed once it played its trial games.
                        "failed" => true,
                        "duplicate" => !played.contains(c.id.as_str()),
                        _ => false,
                    })
                    .count(),
                rated: rows.len(),
                best: rows.first().map(|row| row.1),
                best_ai: rows.first().map(|row| row.0.clone()),
                typical: typical(&rows),
                gain_of: gains.len(),
                gain: median(&mut gains),
                tokens: (!known.is_empty()).then(|| known.iter().sum()),
                tokens_of: known.len(),
                ratings: rows,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.typical
            .unwrap_or(f64::MIN)
            .total_cmp(&a.typical.unwrap_or(f64::MIN))
    });
    out
}
