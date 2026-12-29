//! The nightly game's stages as CI measures them on `dev`: one stage report per
//! commit and stage (artifacts `game-score-*` of runs on pushes, each an
//! `entry.json`), and the daily count of instructions by part of the tick
//! (artifacts `game-stage-<stage>` of the scheduled run, each an `outcome.json`).
use super::{Reader, Result, runs::Run, unzip};
use crate::site::{game::Tracked, store::Row};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// The unexpired artifacts of `run` whose name starts with `prefix`. A failed
/// listing is an error: the run must be read again, never skipped.
pub(super) fn artifacts(reader: &Reader, run: u64, prefix: &str) -> Result<Vec<(u64, String)>> {
    let path = format!("repos/{}/actions/runs/{run}/artifacts", reader.repository);
    Ok(reader
        .pages(&path, "artifacts", 1)?
        .iter()
        .filter(|a| !a.get("expired").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|a| Some((a.get("id")?.as_u64()?, a.get("name")?.as_str()?.to_owned())))
        .filter(|(_, name)| name.starts_with(prefix))
        .collect())
}

/// The JSON file of an artifact whose name ends with `suffix`. A failed
/// download is an error; an archive without that file, or a file that is not
/// JSON, holds nothing to collect (`None`), and is said on standard error.
pub(super) fn file(reader: &Reader, id: u64, suffix: &str) -> Result<Option<Value>> {
    let bytes = (reader.bytes)(&format!(
        "repos/{}/actions/artifacts/{id}/zip",
        reader.repository
    ))?;
    let parsed = unzip(&bytes, suffix).and_then(|text| serde_json::from_str(&text).ok());
    if parsed.is_none() {
        eprintln!("site collect: artifact {id} holds no readable {suffix}; skipped");
    }
    Ok(parsed)
}

/// A number at a dotted path; booleans and other values are not numbers.
fn at(node: &Value, path: &str) -> Option<f64> {
    path.split('.')
        .try_fold(node, |node, part| node.get(part))
        .filter(|v| v.is_number())
        .and_then(Value::as_f64)
}

/// The stage rows of one `entry.json`: one per stage scenario with a
/// `measure` window, each tracked row's value from the window (or its
/// `service` part). Counts made before 3 December 11:48 UTC covered one thread
/// only; reports without `per_tick_main` keep no `cost.counted.` row.
pub(crate) fn entry_rows(
    entry: &Value,
    commits: &HashMap<String, String>,
    tracked: &[Tracked],
    names: &BTreeMap<String, String>,
) -> Vec<Row> {
    let Some(sha) = entry.get("revision").and_then(Value::as_str) else {
        return vec![];
    };
    let stored = entry.get("stored_at").and_then(Value::as_i64).unwrap_or(0);
    let when = commits
        .get(sha)
        .cloned()
        .unwrap_or_else(|| crate::ci_report::calendar::iso(stored));
    let report = entry.get("report").cloned().unwrap_or_default();
    let map: String = report
        .pointer("/header/map_hash")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(8)
        .collect();
    let scenarios = report
        .get("scenarios")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    scenarios
        .iter()
        .filter_map(|scenario| {
            let stage = scenario.get("id")?.as_str()?.strip_prefix("stage-")?;
            let windows = scenario.get("windows")?.as_array()?;
            let measure = windows.iter().find(|w| w.get("id").and_then(Value::as_str) == Some("measure"))?;
            let old_count = at(measure, "cost.counted.per_tick_main").is_none();
            let mut row = json!({
                "id": format!("{}|{stage}", &sha[..8.min(sha.len())]),
                "when": when,
                "sha": &sha[..8.min(sha.len())],
                "stage": stage,
                "map": map,
                "place": names.get(&map).cloned().unwrap_or_else(|| map.clone()),
                "on_dev_history": u8::from(commits.contains_key(sha)),
                "deterministic": u8::from(scenario.pointer("/determinism/holds").and_then(Value::as_bool).unwrap_or(false)),
                "stored_at": stored,
                "drops": entry.get("drops").and_then(Value::as_str).unwrap_or(""),
            });
            let fields = row.as_object_mut()?;
            for item in tracked {
                if old_count && item.path.starts_with("cost.counted.") {
                    continue;
                }
                let value = at(measure, &item.path).or_else(|| at(measure.get("service")?, &item.path));
                if let Some(value) = value {
                    fields.insert(item.path.clone(), json!(value));
                }
            }
            Some(fields.clone())
        })
        .collect()
}

/// Stage rows of the game-score artifacts of `runs` (pushes to dev). When a
/// commit was played twice, the later report wins (`stored_at`).
pub(crate) fn rows(
    reader: &Reader,
    runs: &[Run],
    commits: &HashMap<String, String>,
    tracked: &[Tracked],
    names: &BTreeMap<String, String>,
) -> Result<Vec<Row>> {
    let mut best: BTreeMap<String, Row> = BTreeMap::new();
    for run in runs.iter().filter(|r| r.event == "push" && r.finished()) {
        for (id, _) in artifacts(reader, run.id, "game-score-")? {
            let Some(entry) = file(reader, id, "entry.json")? else {
                continue;
            };
            for row in entry_rows(&entry, commits, tracked, names) {
                let key = row
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let newer = best.get(&key).is_none_or(|old| {
                    old.get("stored_at").and_then(Value::as_i64)
                        <= row.get("stored_at").and_then(Value::as_i64)
                });
                if newer {
                    best.insert(key, row);
                }
            }
        }
    }
    Ok(best.into_values().collect())
}

/// The part of the tick an instruction row names, as the daily count words it.
pub(crate) fn part_of(what: &str) -> Option<String> {
    let what = what.trim();
    if what.starts_with(", all threads") {
        return Some("all parts".into());
    }
    let rest = what.strip_prefix(':')?;
    Some(rest.split('(').next()?.trim().to_owned())
}

/// The rows of one daily `outcome.json` section: one per part of the tick.
pub(crate) fn daily_rows(
    day: &str,
    stage: &str,
    outcome: &Value,
    names: &BTreeMap<String, String>,
) -> Vec<Row> {
    let section = outcome.get("section").and_then(Value::as_str).unwrap_or("");
    let sha: String = outcome
        .get("head")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(8)
        .collect();
    let map = section.split("on map ").nth(1).map(|rest| {
        rest.chars()
            .take_while(char::is_ascii_hexdigit)
            .take(8)
            .collect::<String>()
    });
    let place = map.map(|m| names.get(&m).cloned().unwrap_or(m));
    let int = |text: &str| text.trim().replace(',', "").parse::<u64>().ok();
    let (mut units, mut over) = (None, None);
    let mut parts: Vec<(String, u64)> = Vec::new();
    for line in section.lines() {
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').collect();
        let [label, value, ..] = cells[..] else {
            continue;
        };
        if label.trim() == "units alive at the end" {
            units = int(value);
        } else if label.trim() == "ticks from the first counted one to the last" {
            over = int(value);
        } else if let Some(what) = label.trim_start().strip_prefix("instructions per tick")
            && let (Some(part), Some(value)) = (part_of(what), int(value))
        {
            parts.push((part, value));
        }
    }
    let Some(total) = parts.iter().find(|(p, _)| p == "all parts").map(|p| p.1) else {
        return vec![];
    };
    if parts.len() < 3 || total == 0 {
        return vec![];
    }
    parts
        .into_iter()
        .filter_map(|(part, value)| {
            let row = json!({
                "id": format!("{day}|{stage}|{part}"),
                "day": day,
                "sha": sha,
                "place": place,
                "stage": stage,
                "units": units,
                "over": over,
                "part": part,
                "instructions_per_tick": value,
                "millions_per_tick": (value as f64 / 1e5).round() / 10.0,
                "share_pct": (value as f64 / total as f64 * 1000.0).round() / 10.0,
                "per_unit": units.filter(|u| *u > 0).map(|u| (value as f64 / u as f64).round()),
            });
            row.as_object().cloned()
        })
        .collect()
}

/// Daily counts of the scheduled runs among `runs`.
pub(crate) fn daily(
    reader: &Reader,
    runs: &[Run],
    names: &BTreeMap<String, String>,
) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    for run in runs
        .iter()
        .filter(|r| r.event == "schedule" && r.finished())
    {
        let day = run.created.get(..10).unwrap_or("");
        for (id, name) in artifacts(reader, run.id, "game-stage-")? {
            let stage = &name["game-stage-".len()..];
            let Some(outcome) = file(reader, id, "outcome.json")? else {
                continue;
            };
            rows.extend(daily_rows(day, stage, &outcome, names));
        }
    }
    Ok(rows)
}
