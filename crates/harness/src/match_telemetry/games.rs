//! The frame reports of the owner's own games (#1109, step 8): every match the owner's build
//! recorded under one directory (`local-assets/map-packages/matches/<world id>/telemetry.jsonl`),
//! newest first, with the frames of the whole match beside its ten-minute windows. The reports stay
//! on the machine the owner plays on: CI cannot read them, and nothing here uploads them.
use super::{FrameSummary, FrameTotals, Summary, collect, summaries};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{self, BufReader},
    path::Path,
    time::UNIX_EPOCH,
};

/// The name of a match's log in its world's directory.
const LOG: &str = "telemetry.jsonl";

#[derive(Debug, Serialize)]
pub(super) struct Game {
    /// The world's directory name (its id).
    pub(super) world: String,
    /// When the log was last written, in milliseconds since 1970.
    pub(super) written_ms: u64,
    pub(super) client_reports: u64,
    pub(super) still: FrameSummary,
    pub(super) panning: FrameSummary,
    pub(super) windows: Vec<Summary>,
}

/// One match log.
pub(super) fn game(world: String, written_ms: u64, log: &Path) -> io::Result<Game> {
    let windows = collect(BufReader::new(File::open(log)?))
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", log.display())))?;
    let (mut still, mut panning) = (FrameTotals::default(), FrameTotals::default());
    let mut client_reports = 0;
    for window in windows.values() {
        still.merge(&window.still);
        panning.merge(&window.panning);
        client_reports += window.client_reports;
    }
    Ok(Game {
        world,
        written_ms,
        client_reports,
        still: still.summary(),
        panning: panning.summary(),
        windows: summaries(windows),
    })
}

/// Every match recorded under `directory`, newest first.
pub(super) fn read(directory: &Path) -> io::Result<Vec<Game>> {
    let mut games = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let log = entry.path().join(LOG);
        let Ok(metadata) = fs::metadata(&log) else {
            continue;
        };
        let written_ms = metadata
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            });
        let world = entry.file_name().to_string_lossy().into_owned();
        games.push(game(world, written_ms, &log)?);
    }
    games.sort_by(|a, b| {
        b.written_ms
            .cmp(&a.written_ms)
            .then_with(|| a.world.cmp(&b.world))
    });
    Ok(games)
}

#[cfg(test)]
#[path = "tests/games.rs"]
mod tests;
