//! `scale-match`: the real game server at its promised scale, end to end.
//!
//! Run the release server with its Rust AI, optionally drive a browser,
//! and write tick, process and frame measurements to a JSON report.
mod browser;
mod http;
mod late;
mod procs;
mod report;
mod run;
mod save;
mod setup;
#[cfg(test)]
mod tests;

use super::BoxError;
use clap::{Args, ValueEnum};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum MapSource {
    /// A France-centred 1:30 request with no source layers (procedural terrain).
    Procedural,
    /// A package already held by the server's package directory (`--map-hash`).
    Package,
    /// The flat synthetic ground the AI tests use.
    Flat,
}

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// Record actual applied commands from the initial restored tick, then stop.
    #[arg(long, requires = "save")]
    pub record_commands: Option<PathBuf>,
    #[arg(long, default_value_t = 1500, requires = "record_commands")]
    pub record_ticks: usize,
    /// Resume a .save and its sibling JSON card; seats and map come from the save.
    #[arg(long, conflicts_with_all = ["players", "humans", "tiles", "map", "map_hash", "seed", "start_villagers", "start_militia", "late_game", "browser"])]
    pub save: Option<PathBuf>,
    /// Match seats; the first `--humans` are people, the rest Python AIs.
    #[arg(long, default_value_t = 100)]
    pub players: usize,
    #[arg(long, default_value_t = 1)]
    pub humans: usize,
    /// Map side in two-metre tiles (ratio 30:1 for `procedural`).
    #[arg(long, default_value_t = 16_000)]
    pub tiles: u32,
    /// Villagers every player starts with besides the standard kit (seeded, not played).
    #[arg(long, default_value_t = 0)]
    pub start_villagers: u32,
    /// Militia every player starts with besides the standard kit (seeded, not played).
    #[arg(long, default_value_t = 0)]
    pub start_militia: u32,
    /// Simulation steps per second the server's worlds step and run at
    /// (`AOE_SIM_HZ` and `AOE_TICK_HZ`); default the server's own.
    #[arg(long)]
    pub tick_hz: Option<u32>,
    /// The human (the saved game's, or seat 0 of a new match) watches this
    /// many tiles square around its units at unit zoom, as a player's camera
    /// does (the client asks for at most 512); without it no human watches.
    #[arg(long)]
    pub human_view: Option<i32>,
    /// Wall-clock minutes to observe the match.
    #[arg(long, default_value_t = 20.0)]
    pub minutes: f64,
    #[arg(long, value_enum, default_value_t = MapSource::Procedural)]
    pub map: MapSource,
    /// The package to open for `--map package` (64 hex digits).
    #[arg(long)]
    pub map_hash: Option<String>,
    #[arg(long, default_value = "local-assets/map-packages")]
    pub package_directory: PathBuf,
    #[arg(long, default_value_t = 9_100)]
    pub port: u16,
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
    /// Original-art pack (a `local-assets/packs/<hash>` directory); also `AOE_ASSET_PACK`.
    #[arg(long)]
    pub asset_pack: Option<PathBuf>,
    /// Also drive the human's view in Chromium and record its frame rate.
    #[arg(long)]
    pub browser: bool,
    /// Save the browser's video alongside its report for visual inspection.
    #[arg(long, requires = "browser")]
    pub record_video: bool,
    /// Minutes of browser measurement (half near the village, half over busy ground).
    #[arg(long, default_value_t = 4.0)]
    pub browser_minutes: f64,
    /// Seconds into the run before the browser starts measuring.
    #[arg(long, default_value_t = 120)]
    pub browser_delay: u64,
    /// Where the JSON report goes; default `reports/scale/match/match-<label>-<revision>.json`.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Names the run in the report and its file.
    #[arg(long, default_value = "full")]
    pub label: String,
    #[arg(long, default_value = "aoeworld/browser-tools:1.65.1")]
    pub browser_image: String,
    /// Seed the owner's late game (ages, bases, walls, bridges, working
    /// villagers, armies) and march slot 0's army by script (`late` in the report).
    #[arg(long)]
    pub late_game: bool,
    /// The late game's seat shapes times this factor;
    /// `--tiles` sets the map side.
    #[arg(long, default_value_t = 1.0, requires = "late_game")]
    pub scale: f64,
    /// With `--late-game`, leave slot 0's seeded army where it stands (no scripted
    /// marches), so only the AIs play a long growth run.
    #[arg(long, requires = "late_game")]
    pub no_march: bool,
    /// Save the running game under this name when the run ends, and whenever the file
    /// `target/scale-match/save-now` appears (its first line names that save). Uses the
    /// connected human's token; the save lands in `<package-directory>/saves`.
    #[arg(long, conflicts_with = "save")]
    pub save_as: Option<String>,
    /// Run the server at nice 19 and the bot containers at low CPU shares, so a long
    /// game does not disturb other measurements (instruction counts do not depend on load).
    #[arg(long)]
    pub nice: bool,
    /// Build the server with its sampling profiler and write a flame graph,
    /// folded stacks and top-N table into this directory (keep it in `.cache/`).
    #[arg(long)]
    pub profile: Option<PathBuf>,
    /// Seconds after the server starts before sampling (match creation included).
    #[arg(long, default_value_t = 300, requires = "profile")]
    pub profile_after: u64,
    /// Seconds of sampling.
    #[arg(long, default_value_t = 60, requires = "profile")]
    pub profile_seconds: u64,
}

impl Options {
    /// The rate this run's server steps at.
    pub(super) fn tick_hz(&self) -> u32 {
        self.tick_hz.unwrap_or(aoe_server::Config::DEFAULT_SIM_HZ)
    }
}

pub fn run(options: Options) -> Result<(), BoxError> {
    let mut options = options;
    let saved = save::prepare(&mut options)?;
    run::run(&options, saved)
}
