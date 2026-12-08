//! Seeds the history from the files behind the owner's first metrics page
//! (collected from 3 December 2026, each `{"rows": [...], "meta": [...]}`).
//! Rows the site derives at build time (tracked rows, places) are not copied.
use super::store::{self, Row};
use serde_json::Value;
use std::{fs, path::Path};

/// Backfill file, the source it feeds, and the key it lacks (built from fields).
pub(crate) const FILES: [(&str, &str, Option<&[&str]>); 5] = [
    ("stage_rows.json", "stage_rows", None),
    ("ci_runs.json", "ci_runs", None),
    ("ci_jobs.json", "ci_jobs", Some(&["day", "job"])),
    ("client_rows.json", "client_rows", Some(&["sha", "metric"])),
    ("daily_counts.json", "daily_counts", None),
];

/// The rows of one backfill file, each with its key.
pub(crate) fn rows(text: &str, key_from: Option<&[&str]>) -> Result<Vec<Row>, String> {
    let file: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let rows = file
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("no `rows` array")?;
    rows.iter()
        .map(|row| {
            let mut row = row.as_object().cloned().ok_or("a row is not an object")?;
            if let Some(fields) = key_from {
                let parts: Option<Vec<String>> =
                    fields.iter().map(|f| store::key_of(&row, f)).collect();
                let id = parts.ok_or("a row lacks a key field")?.join("|");
                row.insert("id".into(), Value::String(id));
            }
            // The place-change index is derived again at build time.
            row.remove("list");
            Ok(row)
        })
        .collect()
}

/// Appends every backfill file found in `from` to the history in `data`.
pub(crate) fn run(from: &Path, data: &Path) -> Result<(), String> {
    for (file, name, key_from) in FILES {
        let path = from.join(file);
        let Ok(text) = fs::read_to_string(&path) else {
            eprintln!("site backfill: {} missing, skipped", path.display());
            continue;
        };
        let rows = rows(&text, key_from).map_err(|e| format!("{}: {e}", path.display()))?;
        let source = store::source(name).ok_or(format!("unknown source {name}"))?;
        let count = rows.len();
        let changed = store::append(data, source, rows)?;
        println!("site backfill: {file}: {count} rows, {changed} new or changed");
    }
    Ok(())
}
