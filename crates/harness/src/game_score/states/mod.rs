//! `game-states`: the nightly long game and the states it leaves for pull requests to play from.
//! It plays one game on the real map, every seat by the Rust AI, saves it with the game's own save
//! format at three moments (`long`), plays every saved state twice and keeps only those that load
//! and replay the same way (`check`), and writes what each state is (`describe`, `summary`).
//! The set lives in the Actions cache only (docs/scale/game-states.md); the `game-score` job
//! restores it and plays one scenario per state (`scenarios`).
pub(super) mod check;
pub(crate) mod describe;
mod long;
mod manifest;
mod summary;
#[cfg(test)]
mod tests;

pub(crate) use manifest::{Moment, Status};
#[cfg(test)]
pub(super) use tests::fixture;

use super::{BoxError, resolve_hash};
use clap::Args;
use manifest::{FILE, Manifest};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

/// Game minutes at which the early, the middle and the late state are saved: the economy has
/// opened and the first armies meet (10), the Feudal and Castle ages are under way (25), most seats
/// are Imperial (45; the 100-seat game of docs/balance/france-baseline.md has them there).
const MINUTES: [u64; 3] = [10, 25, 45];

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// The directory that holds the map package. Omitted: the one CI restores from its cache, or
    /// the shared home's.
    #[arg(long)]
    package_directory: Option<PathBuf>,
    /// The package to play on. Omitted: the only package of the directory.
    #[arg(long)]
    map_hash: Option<String>,
    /// Where the set is written (emptied first). Omitted: the states directory of CI or of the
    /// shared home, which the `game-score` job reads.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Seats, all played by the Rust AI.
    #[arg(long, default_value_t = 100)]
    seats: usize,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Worker threads of the long game (a runner of GitHub has four cores).
    #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(1..=64))]
    workers: u32,
    /// Game minutes at which the early, the middle and the late state are saved.
    #[arg(long, value_delimiter = ',', default_values_t = MINUTES)]
    minutes: Vec<u64>,
    /// The same moments in ticks, for a test or a short try: they win over `--minutes`.
    #[arg(long, value_delimiter = ',')]
    ticks: Vec<u64>,
    /// Wall minutes the long game may take: the states it has not reached by then are left out.
    #[arg(long, default_value_t = 75)]
    wall_minutes: u64,
    /// Ticks every state is played twice for, at 1 and at 4 workers, to keep it: the ticks of a
    /// state scenario, so that a state that passes plays the same way in a pull request.
    #[arg(long, default_value_t = 500)]
    check_ticks: u64,
    /// Internal: play the long game and write its states and manifest to `--out`.
    #[arg(long, hide = true)]
    play: bool,
    /// Check the states already in `--out` and rewrite its manifest, without playing: what a hand
    /// does after a state went bad, and what the tests do.
    #[arg(long, hide = true)]
    check_only: bool,
}

impl Options {
    fn directory(&self) -> PathBuf {
        self.out
            .clone()
            .unwrap_or_else(super::pr::home::default_states)
    }

    /// The tick of each moment, early to late.
    fn targets(&self, tick_hz: u64) -> Result<[u64; 3], BoxError> {
        let ticks: Vec<u64> = if self.ticks.is_empty() {
            self.minutes.iter().map(|m| m * 60 * tick_hz).collect()
        } else {
            self.ticks.clone()
        };
        match ticks.as_slice() {
            &[a, b, c] if 0 < a && a < b && b < c => Ok([a, b, c]),
            _ => Err("game-states: name three increasing moments (--minutes or --ticks)".into()),
        }
    }

    fn child_args(&self, directory: &Path, hash: &str, package: &Path) -> Vec<String> {
        let mut args = vec![
            "game-states".to_owned(),
            "--play".into(),
            "--package-directory".into(),
            package.display().to_string(),
            "--map-hash".into(),
            hash.to_owned(),
            "--out".into(),
            directory.display().to_string(),
            "--seats".into(),
            self.seats.to_string(),
            "--seed".into(),
            self.seed.to_string(),
            "--workers".into(),
            self.workers.to_string(),
            "--wall-minutes".into(),
            self.wall_minutes.to_string(),
        ];
        let moments = if self.ticks.is_empty() {
            ("--minutes", &self.minutes)
        } else {
            ("--ticks", &self.ticks)
        };
        let list: Vec<String> = moments.1.iter().map(u64::to_string).collect();
        args.extend([moments.0.to_owned(), list.join(",")]);
        args
    }
}

/// `YYYY-MM-DD` of `seconds` since the epoch, UTC.
pub(super) fn date(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub(super) fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn revision() -> String {
    variable("GITHUB_SHA").unwrap_or_else(super::revision)
}

/// The nightly job: plays the long game, then checks every state it saved.
pub fn run(options: Options) -> Result<(), BoxError> {
    let package = options
        .package_directory
        .clone()
        .unwrap_or_else(super::pr::home::default_packages);
    let hash = match resolve_hash(&package, options.map_hash.as_deref()) {
        Ok(hash) => hash,
        Err(error) => {
            // No map in the cache: say so and end green, as the game-score job does.
            summary::publish(&summary::unavailable(&error.to_string()), None);
            return Ok(());
        }
    };
    let directory = options.directory();
    if options.play {
        return long::play(&options, &package, &hash, &directory);
    }
    options.targets(10)?;
    // `--check-only` checks the states already in the directory (a state that does not load is
    // dropped); otherwise the long game is played first, in a child process (the engine keeps its
    // seats and its pages for the life of the process).
    let status = if options.check_only {
        None
    } else {
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory)?;
        Some(
            Command::new(std::env::current_exe()?)
                .args(options.child_args(&directory, &hash, &package))
                .status()?,
        )
    };
    let manifest: Option<Manifest> = fs::read(directory.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let Some(mut manifest) = manifest else {
        return Err(format!("game-states: no manifest in {}", directory.display()).into());
    };
    // States already saved are checked and kept even when the long game ended badly; the failure
    // is still the job's.
    check::all(&options, &package, &directory, &mut manifest);
    manifest.write(&directory)?;
    summary::publish(&summary::of(&manifest, &directory), Some(&manifest));
    match status {
        Some(status) if !status.success() => {
            Err(format!("game-states: the long game ended badly ({status})").into())
        }
        _ => Ok(()),
    }
}
