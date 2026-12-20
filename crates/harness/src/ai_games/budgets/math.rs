//! The arithmetic of the report: what a slice says about a whole game, and how many games the
//! machine holds at once. Pure functions, so the tests need no game.
use serde::{Deserialize, Serialize};

/// Game ticks in the 30 game minutes of the waste game, the cut and the late-stage audit.
pub(super) const GAME_TICKS: u64 = 30 * 60 * 10;

/// The machine the budget is for (#2316: 12 cores, 14 GB, 3 GB kept free).
#[derive(Clone, Copy, Debug, Serialize)]
pub(in crate::ai_games) struct Machine {
    pub cores: usize,
    pub memory_mib: f64,
    pub reserve_mib: f64,
}

/// What one child run of a start reports about itself.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(in crate::ai_games) struct Probe {
    pub ticks: u64,
    pub play_ms: f64,
    pub rss_at_play_start_kib: u64,
    pub peak_rss_kib: u64,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub(in crate::ai_games) struct Parallel {
    pub by_memory: usize,
    pub by_cpu: usize,
    pub games: usize,
}

impl Machine {
    /// Games that fit at once: each holds `peak_mib` and `workers` cores; the reserve stays free.
    pub fn parallel(&self, peak_mib: f64, workers: usize) -> Parallel {
        let usable = (self.memory_mib - self.reserve_mib).max(0.0);
        let by_memory = if peak_mib > 0.0 {
            (usable / peak_mib).floor() as usize
        } else {
            usize::MAX
        };
        let by_cpu = self.cores / workers.max(1);
        Parallel {
            by_memory,
            by_cpu,
            games: by_memory.min(by_cpu),
        }
    }
}

/// Wall seconds of a full game at the pace the slice played at.
pub(super) fn full_game_seconds(probe: &Probe) -> f64 {
    if probe.ticks == 0 || probe.play_ms <= 0.0 {
        return f64::NAN;
    }
    probe.play_ms / 1000.0 * GAME_TICKS as f64 / probe.ticks as f64
}

/// Paired samples an hour: a pair is two games (the same seed in both candidate orders), so the
/// rate is the games in flight over twice a game's wall time.
pub(super) fn pairs_per_hour(games: usize, game_seconds: f64) -> f64 {
    if game_seconds <= 0.0 || !game_seconds.is_finite() {
        return 0.0;
    }
    games as f64 * 3600.0 / (2.0 * game_seconds)
}

/// How many times slower the counted slice ran than the same slice natively.
pub(super) fn multiplier(counted_ms: f64, native_ms: f64) -> f64 {
    if native_ms <= 0.0 {
        f64::NAN
    } else {
        counted_ms / native_ms
    }
}

pub(super) fn mib(kib: u64) -> f64 {
    kib as f64 / 1024.0
}
