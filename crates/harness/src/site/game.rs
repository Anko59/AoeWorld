//! The game metrics: what `gates/benchmark/rows.json` tracks, measured on the
//! three stages of the nightly game for every commit of `dev`. A port of the
//! owner's first metrics page: rows grouped as the CI comment groups them,
//! the place-change index ("list"), and the like-for-like change, the change
//! inside each stretch of one place multiplied over the stretches.
use super::store::Row;
use crate::game_score::stages::RESIZED;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) const STAGES: [&str; 3] = ["early", "middle", "late"];

/// Place names of the pool's ids; another id is shown as it is.
const PLACE_NAMES: [(&str, &str); 4] = [
    ("anatolia", "Anatolia"),
    ("po-valley", "Po Valley"),
    ("paris-basin", "Paris Basin"),
    ("england", "England"),
];

const GROUPS: [(&str, &str); 17] = [
    ("cost.counted", "Instructions (counted, early stage only)"),
    (
        "efficiency",
        "Cost per result, in milliseconds of runner time",
    ),
    ("viewer", "What one viewer receives"),
    ("size", "Size and growth"),
    ("arrival", "Orders and arrivals"),
    ("planning", "Routes"),
    ("counters", "Engine counters"),
    ("management", "Management"),
    ("fights", "Fights"),
    ("economy", "Economy"),
    ("necks", "Crossings"),
    ("diplomacy", "Diplomacy and allies"),
    ("match_chat", "Diplomacy and allies"),
    ("allied_relic", "Diplomacy and allies"),
    ("choke", "Staged scenes"),
    ("battle", "Staged scenes"),
    ("cost", "Runner timings"),
];

/// One row of `gates/benchmark/rows.json`.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Tracked {
    pub(crate) path: String,
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) kind: Option<String>,
    #[serde(default)]
    pub(crate) better: Option<String>,
    #[serde(default)]
    pub(crate) key: bool,
}

#[derive(Deserialize)]
struct RowsFile {
    rows: Vec<Tracked>,
}

pub(crate) fn tracked(text: &str) -> Result<Vec<Tracked>, String> {
    serde_json::from_str::<RowsFile>(text)
        .map(|file| file.rows)
        .map_err(|e| format!("gates/benchmark/rows.json: {e}"))
}

/// The map hash prefix (8 digits) of each place of `gates/benchmark/pool.json`, with its name.
pub(crate) fn places(pool: &str) -> BTreeMap<String, String> {
    let Ok(pool) = serde_json::from_str::<Value>(pool) else {
        return BTreeMap::new();
    };
    pool.get("places")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|place| {
            let id = place.get("id")?.as_str()?;
            let hash = place.get("package_hash")?.as_str()?;
            let name = PLACE_NAMES
                .iter()
                .find(|(known, _)| *known == id)
                .map_or_else(|| display(id), |(_, name)| (*name).to_owned());
            Some((hash.get(..8)?.to_owned(), name))
        })
        .collect()
}

/// A place's name for people: `meseta` is `Meseta`, `po-valley` is `Po Valley`.
pub(crate) fn display(id: &str) -> String {
    id.split('-')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn group_of(path: &str, kind: Option<&str>) -> &'static str {
    if kind == Some("timing") {
        return "Runner timings";
    }
    GROUPS
        .iter()
        .find(|(prefix, _)| {
            path == *prefix
                || path
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('_'))
        })
        .map_or("Other", |(_, name)| name)
}

pub(crate) fn number(row: &Row, field: &str) -> Option<f64> {
    row.get(field).and_then(Value::as_f64)
}

pub(crate) fn text<'a>(row: &'a Row, field: &str) -> &'a str {
    row.get(field).and_then(Value::as_str).unwrap_or("")
}

/// One stretch of games on one map, in order of first appearance.
#[derive(Clone, Debug)]
pub(crate) struct Stretch {
    pub(crate) list: usize,
    pub(crate) map: String,
    pub(crate) place: String,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) commits: usize,
    pub(crate) units: [Option<u64>; 3],
}

/// Stage rows in time order, each with the number of its stretch (1-based).
pub(crate) fn number_stretches(rows: &mut [Row]) -> Vec<String> {
    rows.sort_by(|a, b| {
        (text(a, "when"), text(a, "stage")).cmp(&(text(b, "when"), text(b, "stage")))
    });
    let mut order: Vec<String> = Vec::new();
    for row in rows.iter_mut() {
        let map = text(row, "map").to_owned();
        let position = order.iter().position(|m| *m == map).unwrap_or_else(|| {
            order.push(map.clone());
            order.len() - 1
        });
        row.insert("list".into(), Value::from(position + 1));
    }
    order
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(values[n / 2]),
        _ => Some((values[n / 2 - 1] + values[n / 2]) / 2.0),
    }
}

/// The stretches of the stage rows (numbered first by [`number_stretches`]).
pub(crate) fn stretches(
    rows: &[Row],
    order: &[String],
    names: &BTreeMap<String, String>,
) -> Vec<Stretch> {
    order
        .iter()
        .enumerate()
        .map(|(index, map)| {
            let mine: Vec<&Row> = rows.iter().filter(|r| text(r, "map") == map).collect();
            let mut shas: Vec<&str> = mine.iter().map(|r| text(r, "sha")).collect();
            shas.sort_unstable();
            shas.dedup();
            let units = STAGES.map(|stage| {
                median(
                    mine.iter()
                        .filter(|r| text(r, "stage") == stage)
                        .filter_map(|r| number(r, "size.units"))
                        .collect(),
                )
                .map(|v| v as u64)
            });
            // The pool's name first; a stored id (`meseta`) is shown capitalised.
            let place = names
                .get(map)
                .cloned()
                .or_else(|| {
                    mine.iter()
                        .map(|r| text(r, "place"))
                        .find(|p| !p.is_empty() && *p != map)
                        .map(display)
                })
                .unwrap_or_else(|| map.clone());
            Stretch {
                list: index + 1,
                map: map.clone(),
                place,
                from: mine
                    .iter()
                    .map(|r| text(r, "when"))
                    .min()
                    .unwrap_or("")
                    .to_owned(),
                to: mine
                    .iter()
                    .map(|r| text(r, "when"))
                    .max()
                    .unwrap_or("")
                    .to_owned(),
                commits: shas.len(),
                units,
            }
        })
        .collect()
}

/// Whether a tracked row is a count of instructions: it compares only with counts of the same [`way`].
pub(crate) fn counted(path: &str) -> bool {
    path.starts_with("cost.counted.")
}

/// Over how many ticks the counted ones of a game were spread; 0 while they lay side by side,
/// until 27 December (#2957). `None` where nothing was counted.
pub(crate) fn way(row: &Row) -> Option<u64> {
    number(row, "cost.counted.per_tick")?;
    Some(number(row, "cost.counted.over_ticks").map_or(0, |ticks| ticks as u64))
}

/// The visit of each game, in time order, from its map, the units alive and, for a count of
/// instructions, its [`way`]. A visit ends when the map changes, the stage gets another size or
/// the count is made another way: numbers compare only within one.
pub(crate) fn visits(
    games: impl Iterator<Item = (Option<usize>, Option<f64>, Option<u64>)>,
) -> Vec<usize> {
    let (mut visit, mut size, mut way) = (0, None::<f64>, None::<u64>);
    let mut map: Option<Option<usize>> = None;
    games
        .map(|(now, units, made)| {
            let units = units.filter(|u| *u > 0.0);
            let resized = size
                .zip(units)
                .is_some_and(|(a, b)| (a / b).max(b / a) >= RESIZED);
            let anew = way.zip(made).is_some_and(|(a, b)| a != b);
            if map.is_some_and(|m| m != now) || resized || anew {
                (visit, size) = (visit + 1, None);
            }
            map = Some(now);
            size = units.or(size);
            way = made.or(way);
            visit
        })
        .collect()
}

/// How many times the game moved to another map, rows in time order.
pub(crate) fn moves(rows: &[Row]) -> usize {
    let lists: Vec<Option<f64>> = rows.iter().map(|r| number(r, "list")).collect();
    lists.windows(2).filter(|pair| pair[0] != pair[1]).count()
}

/// The latest value and like-for-like change of one metric on one stage.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Change {
    pub(crate) latest: f64,
    pub(crate) latest_sha: String,
    pub(crate) points: usize,
    /// Percent; `None` when a stretch starts at zero or, for counts, under 20.
    pub(crate) change: Option<f64>,
}

/// The like-for-like index of each point (100 at the first), `None` where
/// the metric is absent or a stretch starts at zero.
pub(crate) fn chain(points: &[(usize, f64)]) -> Vec<Option<f64>> {
    let (mut index, mut current, mut base, mut start) = (100.0, None, 0.0, 100.0);
    points
        .iter()
        .map(|&(list, value)| {
            if current != Some(list) {
                (current, base, start) = (Some(list), value, index);
                return Some(index);
            }
            if base == 0.0 {
                return None;
            }
            index = start * value / base;
            Some(index)
        })
        .collect()
}

/// [`Change`] of `path` on `stage`, from stage rows numbered by stretch.
pub(crate) fn change(rows: &[Row], stage: &str, path: &str) -> Option<Change> {
    let games: Vec<&Row> = rows.iter().filter(|r| text(r, "stage") == stage).collect();
    let map = |r: &&Row| number(r, "list").map(|list| list as usize);
    let made = |r: &&Row| way(r).filter(|_| counted(path));
    let points: Vec<(usize, f64, &str)> = visits(
        games
            .iter()
            .map(|r| (map(r), number(r, "size.units"), made(r))),
    )
    .into_iter()
    .zip(&games)
    .filter_map(|(visit, r)| Some((visit, number(r, path)?, text(r, "sha"))))
    .collect();
    let last = points.last()?;
    let share = path.ends_with("_permille");
    let mut sound = true;
    let mut current = None;
    for &(list, value, _) in &points {
        if current != Some(list) {
            current = Some(list);
            if value == 0.0 || (!share && value.abs() < 20.0) {
                sound = false;
            }
        }
    }
    let index = chain(&points.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>());
    let final_index = index
        .iter()
        .rev()
        .flatten()
        .next()
        .copied()
        .unwrap_or(100.0);
    Some(Change {
        // The raw value: `show` prints a per-mille row as a percent.
        latest: last.1,
        latest_sha: last.2.to_owned(),
        points: points.len(),
        change: sound.then(|| ((final_index - 100.0) * 10.0).round() / 10.0),
    })
}

/// "good", "bad" or "flat": whether a change goes the way the metric should.
pub(crate) fn tone(change: Option<f64>, better: Option<&str>) -> &'static str {
    match (change, better) {
        (Some(c), Some(b)) if c.abs() >= 0.05 && (b == "lower" || b == "higher") => {
            if (c < 0.0) == (b == "lower") {
                "good"
            } else {
                "bad"
            }
        }
        _ => "flat",
    }
}

/// How often a tracked row is measured, as the first page said it.
pub(crate) fn measured(seen: bool, path: &str) -> &'static str {
    if seen {
        "every push to dev"
    } else if path.starts_with("cost.counted.phases") {
        "on request and in the daily run"
    } else if path.starts_with("choke.") || path.starts_with("battle.") {
        "staged scenes only, not played in CI since 1 December"
    } else {
        "never seen in a stage game"
    }
}
