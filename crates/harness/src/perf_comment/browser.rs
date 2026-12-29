//! The browser rows of the performance comment (#1109, step 7): the work Chromium is asked for per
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

/// One row: its label, the newest `dev` value measured on the same map, this pull request's value,
/// and a note.
pub(crate) struct Line {
    pub(crate) label: String,
    pub(crate) dev: Option<u64>,
    pub(crate) pr: Option<u64>,
    pub(crate) note: String,
}

/// The rows for this pull request's counters `pr`, against the `dev` runs `devs` (newest first).
/// Nothing when the pull request measured nothing.
pub(crate) fn lines(devs: &[Option<&Browser>], pr: Option<&Browser>) -> Vec<Line> {
    let (Some(pr), Ok(known)) = (pr, known()) else {
        return Vec::new();
    };
    let dev = devs.iter().flatten().find(|dev| dev.package == pr.package);
    let map = &pr.package[..8.min(pr.package.len())];
    let script = format!("Chromium, {}-frame script, map {map}", pr.frames);
    let dev = dev.filter(|dev| dev.frames == pr.frames);
    let note = if !pr.repeatable {
        format!("{script}: the runs differ by more than 1%")
    } else if dev.is_none() {
        format!("{script}: no recent `dev` run on this map")
    } else {
        script
    };
    // Over the whole script: a counter under one per frame (a scene build every eighth frame)
    // would round to zero per frame.
    let pick = |browser: &Browser, counter: &str| {
        browser
            .counters
            .get(counter)
            .map(|mean| (mean * browser.frames as f64).round() as u64)
    };
    known
        .iter()
        .map(|row| Line {
            label: row.label.clone(),
            dev: dev.and_then(|dev| pick(dev, &row.counter)),
            pr: pick(pr, &row.counter),
            note: note.clone(),
        })
        .collect()
}
