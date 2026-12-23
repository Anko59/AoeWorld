//! When the next tick is due.
use std::time::Duration;
use tokio::time::{Instant, Interval, interval_at};

/// Ticks that may run back to back after a hitch; what is older is given up, so
/// an overloaded server never owes minutes of fast play.
const MADE_UP: u32 = 3;

/// Ticks fall due at a fixed distance from each other. One that runs late
/// makes the next ones start sooner after it, and the match keeps its time; a
/// skipped tick would be time the match loses for good.
pub(crate) struct GameClock {
    world: u64,
    due: Interval,
}

impl GameClock {
    pub(crate) fn new(period: Duration) -> Self {
        Self {
            world: 0,
            due: interval_at(Instant::now(), period),
        }
    }

    /// Waits for the next tick of this world, and tells when it was due.
    pub(crate) async fn next(&mut self, world: u64, period: Duration) -> Instant {
        if self.world != world || self.due.period() != period {
            self.world = world;
            self.due = interval_at(Instant::now() + period, period);
        }
        self.due.tick().await
    }

    /// Ticks ran without waiting for this clock: it owes nothing for them.
    pub(crate) fn start_over(&mut self) {
        self.due.reset();
    }

    /// Call when the tick that was due at `due` is over.
    pub(crate) fn settle(&mut self, due: Instant, paused: bool) {
        if let Some(next) = restart(due, Instant::now(), self.due.period(), paused) {
            self.due.reset_at(next);
        }
    }
}

/// When the clock is set again: at once after a pause, which owes nothing, and
/// when more ticks are owed than are made up.
fn restart(due: Instant, now: Instant, period: Duration, paused: bool) -> Option<Instant> {
    let late = now.saturating_duration_since(due);
    if paused {
        (late >= period).then(|| now + period)
    } else {
        (late >= period * (MADE_UP + 1)).then(|| now - period * (MADE_UP - 1))
    }
}

#[cfg(test)]
mod tests;
