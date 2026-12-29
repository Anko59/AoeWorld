//! The browser rows of the performance page (#1109, step 7): the work Chromium is asked for per
//! frame while a fixed camera script moves over the map of the nightly benchmark game
//! (`make client-frame-bench`, `browser/bench/frame.mjs`). The counters count calls and bytes,
//! never time, so one run is the number and no band is needed. `gates/benchmark/browser-rows.json`
//! names and orders them.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

const ROWS: &str = include_str!("../../../../gates/benchmark/browser-rows.json");

/// The file of the `performance-report` artifact that holds them.
pub(crate) const FILE: &str = "browser.json";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Known {
    pub(crate) counter: String,
    pub(crate) label: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rows {
    #[allow(dead_code)]
    doc: String,
    rows: Vec<Known>,
}

/// The rows of the file, in the comment's order.
pub(crate) fn known() -> Result<Vec<Known>, String> {
    serde_json::from_str::<Rows>(ROWS)
        .map(|rows| rows.rows)
        .map_err(|error| format!("gates/benchmark/browser-rows.json: {error}"))
}

/// One run's counters, as `client-frame-bench --summary` writes them.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Browser {
    /// The map package the camera moved over: the numbers of two maps are not compared.
    pub(crate) package: String,
    /// The frames of the camera script.
    pub(crate) frames: u64,
    /// The runs gave the same counters within 1%.
    pub(crate) repeatable: bool,
    /// Each counter's mean per frame; the comment shows it over the whole script.
    pub(crate) counters: BTreeMap<String, f64>,
}

pub(crate) fn read(dir: &Path) -> Option<Browser> {
    serde_json::from_slice(&fs::read(dir.join(FILE)).ok()?).ok()
}

/// Counters over the full script. A scene built once every eight
/// frames would round to zero when reported per frame.
pub(crate) fn lines(browser: &Browser) -> Result<Vec<(String, u64)>, String> {
    Ok(known()?
        .into_iter()
        .filter_map(|row| {
            let mean = browser.counters.get(&row.counter)?;
            Some((row.label, (mean * browser.frames as f64).round() as u64))
        })
        .collect())
}
