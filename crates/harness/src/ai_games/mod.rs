//! `make ai-games`: small headless games played by the Rust AI, one JSON line
//! per game with its result record (`HeadlessMatch::play_to_result`). The
//! record holds no timing or worker count, so the file is the same at any
//! worker count for the same seeds (#2316 task 1).
#[cfg(test)]
mod tests;

use aoe_server::{HeadlessMatch, HeadlessPlan};
use clap::Args;
use serde::Serialize;
use std::{fs, io::Write, path::PathBuf};

pub type BoxError = Box<dyn std::error::Error>;

/// Ticks of one game minute at the default simulation rate (10 per second).
const TICKS_PER_MINUTE: u64 = 60 * 10;

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// Games to play; game k uses seed `seed + k`. Every seat runs the same AI until candidates
    /// can be placed per seat, so a repeated seed would only repeat the game.
    #[arg(long, default_value_t = 2)]
    games: u32,
    /// Seats per game, all the Rust AI.
    #[arg(long, default_value_t = 2)]
    seats: usize,
    /// Side of the square map in tiles.
    #[arg(long, default_value_t = 128)]
    side_tiles: u32,
    /// Most ticks a game is played (default 12 game minutes).
    #[arg(long, default_value_t = 12 * TICKS_PER_MINUTE)]
    ticks: u64,
    /// Ticks between samples (default one game minute).
    #[arg(long, default_value_t = TICKS_PER_MINUTE)]
    sample_ticks: u64,
    /// Seed of the first game.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Rayon and runtime worker threads. Never changes the output.
    #[arg(long, default_value_t = 1)]
    workers: usize,
    /// Output file: one JSON line per game, in game order.
    #[arg(long, default_value = ".cache/ai-games/games.jsonl")]
    out: PathBuf,
    /// Directory for the tiny map packages.
    #[arg(long, default_value = ".cache/ai-games/packages")]
    packages: PathBuf,
}

#[derive(Serialize)]
struct Line<'a> {
    game: u32,
    seed: u64,
    map_hash: &'a str,
    seats: usize,
    cap_ticks: u64,
    result: &'a serde_json::Value,
}

pub fn run(options: Options) -> Result<(), BoxError> {
    if options.games == 0 || options.seats < 2 {
        return Err("ai-games needs at least one game and two seats".into());
    }
    rayon::ThreadPoolBuilder::new()
        .num_threads(options.workers.max(1))
        .build_global()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(options.workers.max(2))
        .enable_all()
        .build()?;
    let lines = runtime.block_on(play_all(&options))?;
    if let Some(parent) = options.out.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create(&options.out)?;
    for line in &lines {
        writeln!(file, "{line}")?;
    }
    eprintln!(
        "ai-games: {} games written to {}",
        lines.len(),
        options.out.display()
    );
    Ok(())
}

async fn play_all(options: &Options) -> Result<Vec<String>, BoxError> {
    fs::create_dir_all(&options.packages)?;
    let mut lines = Vec::new();
    for game in 0..options.games {
        let seed = options.seed + u64::from(game);
        let map_hash =
            HeadlessMatch::store_square_package(&options.packages, options.side_tiles, seed)?;
        let plan = HeadlessPlan {
            package_directory: options.packages.clone(),
            map_hash: map_hash.clone(),
            seats: options.seats,
            seed,
            late_game_percent: None,
            record_orders: false,
            human: false,
        };
        let headless = HeadlessMatch::start(&plan).await?;
        let result = serde_json::to_value(
            headless
                .play_to_result(options.ticks, options.sample_ticks)
                .await,
        )?;
        lines.push(serde_json::to_string(&Line {
            game,
            seed,
            map_hash: &map_hash,
            seats: options.seats,
            cap_ticks: options.ticks,
            result: &result,
        })?);
    }
    Ok(lines)
}
