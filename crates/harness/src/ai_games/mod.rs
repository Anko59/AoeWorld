//! `make ai-games`: small headless games played by the Rust AI, one JSON line
//! per game with its result record (`HeadlessMatch::play_to_result`). The
//! record holds no timing or worker count, so the file is the same at any
//! worker count for the same seeds (#2316 task 1).
mod child;
mod registry;
mod runner;
pub(crate) use child::run as run_child;
#[cfg(test)]
mod tests;

use aoe_ai::{Candidate as _, Config, Reference};
use aoe_server::MAX_MATCH_SLOTS;
use clap::Args;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::time::Duration;
use std::{fs, io::Write, path::PathBuf};

pub type BoxError = Box<dyn std::error::Error>;

/// Ticks of one game minute at the default simulation rate (10 per second).
const TICKS_PER_MINUTE: u64 = 60 * 10;

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// Seeds to play, starting at --seed.
    #[arg(long, default_value_t = 2)]
    games: u32,
    /// JSON array of seat overrides, e.g. [{},{"code":"default","decision_hz":1}].
    #[arg(long)]
    candidates: Option<PathBuf>,
    /// Replay each seed with the candidate order reversed.
    #[arg(long)]
    rotate: bool,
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
    /// Wall time per child, in seconds.
    #[arg(long, default_value_t = 110)]
    wall_seconds: u64,
    /// Per-child virtual address space, in MiB.
    #[arg(long, default_value_t = 2048)]
    memory_mib: u32,
    /// Fail after this many game minutes without an AI order.
    #[arg(long, default_value_t = 2)]
    idle_minutes: u32,
    /// Total decisions across all seats per game.
    #[arg(long, default_value_t = 1_000_000)]
    max_decisions: u64,
    #[cfg(test)]
    #[arg(skip)]
    faults: Vec<&'static str>,
    /// Maximum concurrent game processes.
    #[arg(long, default_value_t = 1)]
    workers: usize,
    /// Output file: one JSON line per game, in game order.
    #[arg(long, default_value = ".cache/ai-games/games.jsonl")]
    out: PathBuf,
    /// Directory for the tiny map packages.
    #[arg(long, default_value = ".cache/ai-games/packages")]
    packages: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Game {
    game: usize,
    revision: String,
    candidates: Vec<Candidate>,
    // Freeze the input before spawning. Reparse the same bytes in each child
    // so floating-point overrides never take an extra JSON round trip.
    configs: Vec<Box<RawValue>>,
    seed: u64,
    packages: PathBuf,
    side_tiles: u32,
    ticks: u64,
    sample_ticks: u64,
    memory_mib: u32,
    idle_ticks: u64,
    max_decisions: u64,
    #[cfg(test)]
    fault: String,
}

impl Game {
    fn failed(&self, reason: String) -> String {
        self.line(None, None, Some(reason))
    }

    fn line(
        &self,
        map_hash: Option<String>,
        result: Option<serde_json::Value>,
        reason: Option<String>,
    ) -> String {
        let outcome = result.as_ref().map_or("failed", |r| {
            r["condition"].as_str().expect("game condition")
        });
        serde_json::json!({
            "game": self.game,
            "revision": self.revision,
            "rules_version": 1,
            "candidates": self.candidates,
            "seed": self.seed,
            "map_hash": map_hash,
            "seats": self.configs.len(),
            "cap_ticks": self.ticks,
            "outcome": outcome,
            "reason": reason,
            "result": result,
        })
        .to_string()
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Candidate {
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    hash: String,
    decision_hz: f64,
}

impl Candidate {
    fn new(config: &Config) -> Result<Self, BoxError> {
        config.validate_against_default()?;
        if config.decision_hz < 0.05 || !config.decision_hz.is_finite() {
            return Err("decision_hz must be finite and at least 0.05".into());
        }
        // Hash the full typed config in declaration order, independent of input key
        // order, whitespace and whether defaults were spelled out.
        let name = config.strategy.name();
        let code = (name != Reference.name()).then_some(name);
        let mut hash = blake3::Hasher::new();
        if let Some(name) = code {
            hash.update(registry::build_id()?.as_bytes());
            hash.update(name.as_bytes());
            hash.update(&[0]);
        }
        hash.update(&serde_json::to_vec(config)?);
        Ok(Self {
            code: code.map(str::to_owned),
            hash: hash.finalize().to_hex().to_string(),
            decision_hz: config.decision_hz,
        })
    }
}

pub fn run(options: Options) -> Result<(), BoxError> {
    if options.games == 0 || options.seats < 2 {
        return Err("ai-games needs at least one game and two seats".into());
    }
    let lines = play_all(&options)?;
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

fn play_all(options: &Options) -> Result<Vec<String>, BoxError> {
    if options.seats > MAX_MATCH_SLOTS {
        return Err(format!("ai-games supports at most {MAX_MATCH_SLOTS} seats").into());
    }
    let configs: Vec<Box<RawValue>> = match &options.candidates {
        Some(path) => serde_json::from_slice(&fs::read(path)?)?,
        None => vec![RawValue::from_string("{}".into())?; options.seats],
    };
    if configs.len() != options.seats {
        return Err("expected one candidate per seat".into());
    }
    let candidates = configs
        .iter()
        .map(|raw| Candidate::new(&registry::parse(raw.get())?))
        .collect::<Result<Vec<_>, _>>()?;
    if options.workers == 0
        || options.wall_seconds == 0
        || options.memory_mib == 0
        || options.idle_minutes == 0
    {
        return Err("workers, wall seconds, memory and idle minutes must be positive".into());
    }
    options
        .seed
        .checked_add(u64::from(options.games - 1))
        .ok_or("seed range overflow")?;
    let revision = crate::ship::git::git(std::path::Path::new("."), &["rev-parse", "HEAD"])?;
    fs::create_dir_all(&options.packages)?;
    let copies = if options.rotate { 2 } else { 1 };
    let count = options.games as usize * copies;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(options.workers.min(count))
        .build()?;
    Ok(pool.install(|| {
        (0..count)
            .into_par_iter()
            .map(|game| {
                let mut request = Game {
                    game,
                    revision: revision.clone(),
                    candidates: candidates.clone(),
                    configs: configs.clone(),
                    seed: options.seed + (game / copies) as u64,
                    packages: options.packages.clone(),
                    side_tiles: options.side_tiles,
                    ticks: options.ticks,
                    sample_ticks: options.sample_ticks,
                    memory_mib: options.memory_mib,
                    idle_ticks: u64::from(options.idle_minutes) * TICKS_PER_MINUTE,
                    max_decisions: options.max_decisions,
                    #[cfg(test)]
                    fault: options.faults.get(game).copied().unwrap_or_default().into(),
                };
                if !game.is_multiple_of(copies) {
                    request.configs.reverse();
                    request.candidates.reverse();
                }
                let wall = Duration::from_secs(options.wall_seconds);
                #[cfg(test)]
                let wall = tests::configure(&mut request, wall);
                request.supervise(wall)
            })
            .collect()
    }))
}
