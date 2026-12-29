//! Browser measurements from the performance reports of batched dev pushes.
use super::{Reader, Result, runs::Run, stages};
use crate::perf_comment::{browser, reports};
use crate::site::store::Row;
use serde_json::json;
use std::{
    collections::HashMap,
    io::{Cursor, Read},
};

fn report(bytes: &[u8]) -> Result<reports::Report> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    // Only copy the fixed inputs the report reader uses, never archive paths.
    for name in [
        "bundle.json",
        "optimized.wasm",
        "optimized.wasm.gz",
        "pressure.json",
        browser::FILE,
    ] {
        let Ok(file) = archive.by_name(name) else {
            continue;
        };
        let mut out = std::fs::File::create(dir.path().join(name)).map_err(|e| e.to_string())?;
        std::io::copy(&mut file.take(64 << 20), &mut out).map_err(|e| e.to_string())?;
    }
    reports::read(dir.path())
}

pub(super) fn rows(
    reader: &Reader,
    runs: &[Run],
    commits: &HashMap<String, String>,
) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    for run in runs.iter().filter(|r| r.event == "push" && r.finished()) {
        let Some(when) = commits.get(&run.sha) else {
            continue;
        };
        for (id, name) in stages::artifacts(reader, run.id, "performance-report")? {
            if name != "performance-report" {
                continue;
            }
            let bytes = (reader.bytes)(&format!(
                "repos/{}/actions/artifacts/{id}/zip",
                reader.repository
            ))?;
            let Ok(report) = report(&bytes) else {
                eprintln!("site collect: no readable bundle in artifact {id}");
                continue;
            };
            if report.revision != run.sha {
                continue;
            }
            let sha = &run.sha[..8.min(run.sha.len())];
            let mut add = |metric: &str, value: Option<u64>| {
                if let Some(value) = value {
                    rows.push(Row::from_iter([
                        ("id".to_owned(), json!(format!("{sha}|{metric}"))),
                        ("when".to_owned(), json!(when)),
                        ("sha".to_owned(), json!(sha)),
                        ("metric".to_owned(), json!(metric)),
                        ("value".to_owned(), json!(value)),
                    ]));
                }
            };
            add("Optimized WASM gzip (bytes)", report.wasm_gzip);
            add("Optimized WASM raw (bytes)", report.wasm_raw);
            if let Some(p) = report.pressure {
                add(
                    "Pressure snapshot latency p50 (µs)",
                    p.snapshot_latency_us.p50,
                );
                add(
                    "Pressure snapshot latency p95 (µs)",
                    p.snapshot_latency_us.p95,
                );
                add("Pressure max response backlog", p.max_response_backlog);
                add("Pressure missed offer deadlines", p.missed_offer_deadlines);
            }
            if let Some(measured) = report.browser {
                for (label, value) in browser::lines(&measured)? {
                    add(&label, Some(value));
                }
            }
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests;
