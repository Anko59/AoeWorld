//! The numbers the pull request section names, read from `gates/benchmark/rows.json`: how to call
//! them, whether they are a cost or an effect, which way is better, and under what name a pull
//! request declares a change to one. Paths are those of a window of the report (`service.*`
//! without its prefix, `efficiency.*`, `cost.*`). The file's `hidden` list names, with a reason,
//! the numbers the section leaves out; a test fails when the game exposes a number neither list
//! names (`docs/scale/benchmark-rows.md`).
use serde::Deserialize;
use std::sync::OnceLock;

const ROWS: &str = include_str!("../../../../../gates/benchmark/rows.json");

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Better {
    Higher,
    Lower,
    Neither,
}

/// A cost (instructions the game spent, counted, or a cost per unit of service), an effect (what
/// it did) or a timing (wall time and memory of a shared runner: never comparable between runs).
/// They come in that order in the comment.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Cost,
    Effect,
    Timing,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Known {
    pub path: String,
    pub label: String,
    pub kind: Kind,
    pub better: Better,
    /// The name in `game-score: <scenario> <name> <change> because <reason>`; `None`: the number
    /// is shown but not judged.
    #[serde(default)]
    pub declare: Option<String>,
    /// Shown even when no merge base is there to compare with.
    #[serde(default)]
    pub headline: bool,
    /// A key row (#1370 rule 6.2): the rows that decide whether a change is "no worse". Each
    /// stage's verdict says in one line whether one of them is worse beyond its spread.
    #[serde(default)]
    pub key: bool,
    /// Limits a pull request may not cross (#1109, step 9; `ci::limits`).
    #[serde(default)]
    pub limits: Vec<Limit>,
}

/// A limit on one scenario's window of a row. Set only on a number `dev` held still for seven
/// days: the stage job checks that history, and fails without it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Limit {
    pub scenario: String,
    #[serde(default = "measure")]
    pub window: String,
    /// The pull request fails above this value.
    #[serde(default)]
    pub above: Option<f64>,
    /// The pull request fails below this value.
    #[serde(default)]
    pub below: Option<f64>,
}

fn measure() -> String {
    "measure".to_owned()
}

/// Numbers left out of the comment on purpose. `*` stands for any run of characters.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Hidden {
    pub path: String,
    pub why: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rows {
    #[allow(dead_code)]
    doc: String,
    pub rows: Vec<Known>,
    pub hidden: Vec<Hidden>,
}

pub(super) fn parse(text: &str) -> Result<Rows, String> {
    let rows: Rows = serde_json::from_str(text).map_err(|error| error.to_string())?;
    for known in &rows.rows {
        for limit in &known.limits {
            if limit.above.is_none() == limit.below.is_none() {
                return Err(format!(
                    "{} ({}): a limit is either `above` or `below`",
                    known.path, limit.scenario
                ));
            }
            // Only a stage job judges limits: a limit elsewhere would never be enforced.
            let scenario = super::super::scenarios::find(&limit.scenario)
                .map_err(|error| format!("{}: {error}", known.path))?;
            let stage = matches!(scenario.start, super::super::scenarios::Start::Stage(_));
            let windows = || scenario.spans.iter().map(|span| span.id);
            if !stage || !windows().any(|id| id == limit.window) {
                return Err(format!(
                    "{} ({} {}): a limit names a window of a stage scenario",
                    known.path, limit.scenario, limit.window
                ));
            }
        }
    }
    for hidden in &rows.hidden {
        if hidden.why.trim().is_empty() {
            return Err(format!("{}: a hidden number says why", hidden.path));
        }
    }
    Ok(rows)
}

fn table() -> &'static Rows {
    static TABLE: OnceLock<Rows> = OnceLock::new();
    // The file is compiled in; a test (`the_committed_rows_file_parses`) proves it reads.
    TABLE.get_or_init(|| parse(ROWS).unwrap_or_default())
}

/// The rows of the comment, in its order.
pub(super) fn known() -> &'static [Known] {
    &table().rows
}

use Better::Neither;

pub(super) fn find(path: &str) -> Option<&'static Known> {
    known().iter().find(|known| known.path == path)
}

/// The words for `path`: its label, or the path itself for a number the table does not know.
pub(super) fn label(path: &str) -> String {
    find(path).map_or_else(|| path.to_owned(), |known| known.label.to_owned())
}

pub(super) fn better(path: &str) -> Better {
    find(path).map_or(Neither, |known| known.better)
}

/// Counted key costs have no effect alias. Use their full path in PR explanations.
pub(super) fn declaration_name(known: &Known) -> Option<&str> {
    known
        .declare
        .as_deref()
        .or_else(|| (known.key && known.better != Better::Neither).then_some(known.path.as_str()))
}

/// The number a declaration named `key` stands for.
pub(super) fn by_declaration(key: &str) -> Option<&'static Known> {
    known()
        .iter()
        .find(|known| declaration_name(known) == Some(key))
}

/// The smallest absolute move of a judged number that can be a finding, whatever its relative
/// size: a count of 2 that becomes 7 is not one. Shares are kept in parts per thousand (10 is one
/// percentage point), ticks are the game's clock (3 is a third of a second).
pub(super) fn floor(path: &str) -> f64 {
    if path.contains("ticks") { 3.0 } else { 10.0 }
}

/// The names a declaration may use, for the line that says which one a typo should have been.
pub(super) fn declarable() -> Vec<&'static str> {
    known().iter().filter_map(declaration_name).collect()
}

/// The key rows (`Known::key`), by path.
pub(super) fn keys() -> Vec<&'static str> {
    known()
        .iter()
        .filter(|known| known.key)
        .map(|known| known.path.as_str())
        .collect()
}

/// A value in words: shares kept in parts per thousand read as percent, whole numbers get
/// thousands separators, efficiency keeps its decimals.
pub(super) fn show(path: &str, value: Option<f64>) -> String {
    let Some(value) = value else {
        return "none".to_owned();
    };
    if path.ends_with("_permille") {
        return format!("{:.1}%", value / 10.0);
    }
    // A whole number, or one of thousands whose decimals say nothing (a median of two counts).
    if (value.fract() == 0.0 || value.abs() >= 1000.0) && value.abs() < 9e15 {
        return grouped(value.round() as i64);
    }
    format!("{value:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

/// 12345 as "12,345", -3 as "-3".
pub(super) fn grouped(number: i64) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    if number < 0 {
        text.insert(0, '-');
    }
    text
}

/// `path` matches `pattern`, where `*` stands for any run of characters.
#[cfg(test)]
pub(super) fn matches(pattern: &str, path: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else {
        return pattern == path;
    };
    let Some(mut rest) = path.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    for (index, part) in parts.iter().enumerate() {
        if index + 1 == parts.len() {
            return rest.ends_with(part);
        }
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.is_empty()
}

/// The reason the file gives for leaving `path` out, if it does.
#[cfg(test)]
pub(super) fn hidden(path: &str) -> Option<&'static str> {
    table()
        .hidden
        .iter()
        .find(|hidden| matches(&hidden.path, path))
        .map(|hidden| hidden.why.as_str())
}

#[cfg(test)]
#[path = "tests/numbers.rs"]
mod tests;
