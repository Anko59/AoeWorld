//! Limits on the numbers of the game section (#1109, step 9). A row of `gates/benchmark/rows.json`
//! may carry a limit for one scenario's window: a pull request whose number crosses it fails its
//! stage job. A limit stands only on numbers `dev` held still: at least seven days of `dev`'s
//! reference entries (`reference`), the oldest six days or more before the newest, all within the
//! number's tolerance of each other. A limit without that history fails the job too, so a limit
//! is never set on a number that still moves on its own.
use super::super::{compare::numbers_of, numbers, spread::Spread};
use serde_json::Value;
use std::collections::BTreeSet;

/// Days of still `dev` numbers a limit needs.
pub(super) const DAYS: u64 = 7;
const DAY_SECONDS: u64 = 86_400;

/// The window `window` of the scenario `scenario` of a game score report.
fn window<'a>(report: &'a Value, scenario: &str, window: &str) -> Option<&'a Value> {
    report
        .get("scenarios")?
        .as_array()?
        .iter()
        .find(|played| played.get("id").and_then(Value::as_str) == Some(scenario))?
        .get("windows")?
        .as_array()?
        .iter()
        .find(|measured| measured.get("id").and_then(Value::as_str) == Some(window))
}

/// The number `path` of a window, under the names of `rows.json`.
pub(super) fn value(window: &Value, path: &str) -> Option<f64> {
    [
        ("service", ""),
        ("efficiency", "efficiency"),
        ("cost", "cost"),
    ]
    .into_iter()
    .find_map(|(section, prefix)| numbers_of(window, section, prefix).remove(path))
    .flatten()
}

/// One limit of one row, for the scenarios a report played.
pub(super) struct Bound<'a> {
    pub path: &'a str,
    pub limit: &'a numbers::Limit,
}

/// The limits of the rows for `scenario`.
pub(super) fn of(scenario: &str) -> Vec<Bound<'static>> {
    numbers::known()
        .iter()
        .flat_map(|known| {
            known.limits.iter().map(|limit| Bound {
                path: known.path.as_str(),
                limit,
            })
        })
        .filter(|bound| bound.limit.scenario == scenario)
        .collect()
}

/// The limits `report` crosses, one line each.
pub(super) fn crossed(report: &Value, bounds: &[Bound<'_>]) -> Vec<String> {
    bounds
        .iter()
        .filter_map(|bound| {
            let limit = bound.limit;
            let measured = window(report, &limit.scenario, &limit.window)?;
            let number = value(measured, bound.path)?;
            let over = limit.above.filter(|&above| number > above);
            let under = limit.below.filter(|&below| number < below);
            match (over, under) {
                (Some(above), _) => Some(format!(
                    "{} {} {}: {number} is above its limit {above}",
                    limit.scenario, limit.window, bound.path
                )),
                (_, Some(below)) => Some(format!(
                    "{} {} {}: {number} is below its limit {below}",
                    limit.scenario, limit.window, bound.path
                )),
                _ => None,
            }
        })
        .collect()
}

/// Whether the history of `dev` earns `bound` its limit: `history` holds the reports `dev` stored
/// and when (seconds since the epoch). `Err` says why not.
pub(super) fn earned(
    bound: &Bound<'_>,
    history: &[(u64, Value)],
    spread: &Spread,
) -> Result<(), String> {
    let limit = bound.limit;
    let numbers: Vec<(u64, f64)> = history
        .iter()
        .filter_map(|(stored_at, report)| {
            let measured = window(report, &limit.scenario, &limit.window)?;
            Some((*stored_at, value(measured, bound.path)?))
        })
        .collect();
    let name = format!("{} {} {}", limit.scenario, limit.window, bound.path);
    let days: BTreeSet<u64> = numbers.iter().map(|(at, _)| at / DAY_SECONDS).collect();
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Err(format!(
            "{name}: a limit needs {DAYS} days of dev numbers, and dev has none"
        ));
    };
    if (days.len() as u64) < DAYS || last - first < DAYS - 1 {
        return Err(format!(
            "{name}: a limit needs {DAYS} days of dev numbers, and dev has {} day(s)",
            days.len()
        ));
    }
    let values: Vec<f64> = numbers.iter().map(|(_, number)| *number).collect();
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let tolerance = spread.tolerance(&limit.scenario, &limit.window, bound.path);
    let still = high - low <= tolerance.min_move
        || (low > 0.0 && (high - low) / low * 100.0 <= tolerance.percent);
    if still {
        Ok(())
    } else {
        Err(format!(
            "{name}: dev's numbers moved from {low} to {high} over {} days, beyond its tolerance: a limit needs still numbers",
            days.len()
        ))
    }
}

#[cfg(test)]
#[path = "tests/limits.rs"]
mod tests;
