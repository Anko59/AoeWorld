//! The check of a state: load it, play a short window twice (at one worker and at four) and compare
//! the world hashes. This is the game score's own run of the state's scenario, so what is checked
//! is exactly what a pull request will play. A state that does not load, crashes, or does not
//! replay the same way is not kept.
use super::Options;
use super::manifest::{Check, Dropped, Entry, Manifest};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

/// The last error lines of a child, in at most 300 characters.
fn why(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let errors: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| {
            line.contains("error") || line.contains("Error") || line.contains("panicked")
        })
        .collect();
    let pick = if errors.is_empty() {
        &lines[lines.len().saturating_sub(2)..]
    } else {
        &errors[errors.len().saturating_sub(2)..]
    };
    pick.join(" | ").chars().take(300).collect()
}

/// What the report of the check says about the run at one worker.
pub(super) fn measured(report: &Value, ticks: u64) -> Result<Check, String> {
    let scenario = &report["scenarios"][0];
    if scenario.is_null() {
        return Err("the check wrote no scenario".to_owned());
    }
    if scenario["determinism"]["holds"] != true {
        let against = &scenario["determinism"]["against"];
        return Err(format!(
            "it does not replay the same way at 1 and 4 workers ({against})"
        ));
    }
    let run = &scenario["determinism"]["runs"][0];
    let seconds = run["tick_seconds"].as_f64().ok_or("no tick time")?;
    Ok(Check {
        ticks,
        fifty_ticks_ms: (seconds / ticks.max(1) as f64 * 50.0 * 1_000.0).round() as u64,
        load_seconds: run["setup_seconds"].as_f64().unwrap_or(0.0),
        final_hash: run["final_hash"].as_str().unwrap_or_default().to_owned(),
    })
}

fn one(
    options: &Options,
    package: &Path,
    directory: &Path,
    entry: &Entry,
    scratch: &Path,
) -> Result<Check, String> {
    let report = scratch.join(format!("{}.json", entry.moment.name()));
    let output = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .arg("game-score")
        .args(["--package-directory", &package.display().to_string()])
        .args(["--states-directory", &directory.display().to_string()])
        .args(["--scenario", &format!("state-{}", entry.moment.name())])
        .args(["--workers", "1,4"])
        .args(["--ticks", &options.check_ticks.to_string()])
        .args(["--out", &report.display().to_string()])
        .output()
        .map_err(|error| format!("the check did not start: {error}"))?;
    if !output.status.success() {
        return Err(format!("the check failed: {}", why(&output)));
    }
    let text = fs::read_to_string(&report).map_err(|error| format!("no report: {error}"))?;
    let report: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    measured(&report, options.check_ticks)
}

/// Checks every state of `manifest`: the ones that pass carry their `check`; the others leave the
/// manifest and the directory, with the reason in `dropped`.
pub(super) fn all(options: &Options, package: &Path, directory: &Path, manifest: &mut Manifest) {
    let Ok(scratch) = tempfile::tempdir() else {
        return;
    };
    // The game score reads the states through the manifest: write what is there to be read.
    if let Err(error) = manifest.write(directory) {
        eprintln!("game-states: the manifest was not written ({error})");
        return;
    }
    let mut kept = Vec::new();
    for mut entry in std::mem::take(&mut manifest.entries) {
        eprintln!("game-states: checking {}", entry.moment.name());
        match one(options, package, directory, &entry, scratch.path()) {
            Ok(check) => {
                entry.check = Some(check);
                kept.push(entry);
            }
            Err(why) => {
                eprintln!("game-states: {} is not kept: {why}", entry.moment.name());
                for extension in ["save", "json"] {
                    let _ = fs::remove_file(directory.join(format!("{}.{extension}", entry.id)));
                }
                manifest.dropped.push(Dropped {
                    moment: entry.moment,
                    why,
                });
            }
        }
    }
    manifest.entries = kept;
}
