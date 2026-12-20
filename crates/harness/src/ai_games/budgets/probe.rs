//! The child side: `ai-games --probe-report <file>` times the play window of its game, notes
//! the memory before and after, and turns Callgrind collection on for that window only (a no-op
//! outside Valgrind). Setup, map loading and the stage start are outside the window.
use super::math::Probe;
use gungraun::client_requests::callgrind;
use std::{sync::Mutex, time::Instant};

struct Window {
    since: Instant,
    ticks: u64,
    play_ms: f64,
    start_kib: u64,
}

static WINDOW: Mutex<Option<Window>> = Mutex::new(None);

fn status_kib(field: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|l| {
            l.strip_prefix(field)?
                .trim()
                .strip_suffix("kB")?
                .trim()
                .parse()
                .ok()
        })
        .unwrap_or(0)
}

/// Call right before a game's `play_to_result`.
pub(in crate::ai_games) fn begin(enabled: bool) {
    if !enabled {
        return;
    }
    let mut window = WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match window.as_mut() {
        Some(w) => w.since = Instant::now(),
        None => {
            *window = Some(Window {
                since: Instant::now(),
                ticks: 0,
                play_ms: 0.0,
                start_kib: status_kib("VmRSS:"),
            });
        }
    }
    callgrind::start_instrumentation();
    callgrind::toggle_collect();
}

/// Call right after it, with the ticks the game was allowed.
pub(in crate::ai_games) fn end(enabled: bool, ticks: u64) {
    if !enabled {
        return;
    }
    callgrind::toggle_collect();
    callgrind::stop_instrumentation();
    if let Some(w) = WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
    {
        w.play_ms += w.since.elapsed().as_secs_f64() * 1000.0;
        w.ticks += ticks;
    }
}

pub(in crate::ai_games) fn write(path: &std::path::Path) -> Result<(), crate::ai_games::BoxError> {
    let window = WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let w = window
        .as_ref()
        .ok_or("the game never reached its play window")?;
    let probe = Probe {
        ticks: w.ticks,
        play_ms: w.play_ms,
        rss_at_play_start_kib: w.start_kib,
        peak_rss_kib: status_kib("VmHWM:"),
    };
    std::fs::write(path, serde_json::to_vec(&probe)?)?;
    Ok(())
}
