//! The site's history: one JSON-lines file per source under `data/` of the
//! `site-data` branch, one row per line, each row keyed by one field. A new
//! row replaces the stored row with the same key; rows are kept in key order
//! of their time field, so the files diff line by line.
use serde_json::{Map, Value};
use std::{fs, path::Path};

pub(crate) type Row = Map<String, Value>;
type Result<T> = std::result::Result<T, String>;

/// A source of the history: its file, the field that names a row, and the
/// field that orders rows in time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Source {
    pub(crate) name: &'static str,
    pub(crate) key: &'static str,
    pub(crate) time: &'static str,
}

/// Every source the site reads. Only these files are ever written or published.
pub(crate) const SOURCES: [Source; 9] = [
    Source {
        name: "stage_rows",
        key: "id",
        time: "when",
    },
    Source {
        name: "ci_runs",
        key: "run",
        time: "when",
    },
    Source {
        name: "ci_jobs",
        key: "id",
        time: "day",
    },
    Source {
        name: "client_rows",
        key: "id",
        time: "when",
    },
    Source {
        name: "daily_counts",
        key: "id",
        time: "day",
    },
    Source {
        name: "pulls",
        key: "number",
        time: "merged_at",
    },
    Source {
        name: "notes",
        key: "number",
        time: "merged_at",
    },
    Source {
        name: "unseen",
        key: "id",
        time: "when",
    },
    Source {
        name: "nights",
        key: "id",
        time: "when",
    },
];

/// Each source by name, for the code that writes it.
pub(crate) const STAGE_ROWS: Source = SOURCES[0];
pub(crate) const CI_RUNS: Source = SOURCES[1];
pub(crate) const CI_JOBS: Source = SOURCES[2];
pub(crate) const CLIENT_ROWS: Source = SOURCES[3];
pub(crate) const DAILY_COUNTS: Source = SOURCES[4];
pub(crate) const PULLS: Source = SOURCES[5];
pub(crate) const NOTES: Source = SOURCES[6];
pub(crate) const UNSEEN: Source = SOURCES[7];
pub(crate) const NIGHTS: Source = SOURCES[8];

pub(crate) fn source(name: &str) -> Option<Source> {
    SOURCES.iter().copied().find(|s| s.name == name)
}

pub(crate) fn path(data: &Path, source: Source) -> std::path::PathBuf {
    data.join("data").join(format!("{}.jsonl", source.name))
}

/// The rows of one source; a missing file has none. A line that is not a
/// JSON object fails the read: the branch is written only by the collector.
pub(crate) fn read(data: &Path, source: Source) -> Result<Vec<Row>> {
    let path = path(data, source);
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(vec![]);
    };
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str::<Row>(line)
                .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))
        })
        .collect()
}

/// The text of a row's key, whatever its JSON type.
pub(crate) fn key_of(row: &Row, field: &str) -> Option<String> {
    match row.get(field)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// `stored` with `new` laid over it: same key, the new row wins. Rows without
/// a key are dropped. Sorted by time, then key.
pub(crate) fn merge(source: Source, stored: Vec<Row>, new: Vec<Row>) -> Vec<Row> {
    let mut rows: std::collections::BTreeMap<String, Row> = std::collections::BTreeMap::new();
    for row in stored.into_iter().chain(new) {
        if let Some(key) = key_of(&row, source.key) {
            rows.insert(key, row);
        }
    }
    let mut rows: Vec<Row> = rows.into_values().collect();
    rows.sort_by(|a, b| {
        let time = |r: &Row| {
            r.get(source.time)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        time(a)
            .cmp(&time(b))
            .then_with(|| key_of(a, source.key).cmp(&key_of(b, source.key)))
    });
    rows
}

/// Writes `rows` as JSON lines, replacing the file.
pub(crate) fn write(data: &Path, source: Source, rows: &[Row]) -> Result<()> {
    let path = path(data, source);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut text = String::new();
    for row in rows {
        text.push_str(&serde_json::to_string(row).map_err(|e| e.to_string())?);
        text.push('\n');
    }
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Adds `new` to the stored rows of `source` and writes the result. Returns
/// how many rows were new or changed.
pub(crate) fn append(data: &Path, source: Source, new: Vec<Row>) -> Result<usize> {
    let stored = read(data, source)?;
    let before: std::collections::HashMap<String, Row> = stored
        .iter()
        .filter_map(|row| Some((key_of(row, source.key)?, row.clone())))
        .collect();
    let changed = new
        .iter()
        .filter(|row| key_of(row, source.key).is_some_and(|key| before.get(&key) != Some(*row)))
        .count();
    write(data, source, &merge(source, stored, new))?;
    Ok(changed)
}
