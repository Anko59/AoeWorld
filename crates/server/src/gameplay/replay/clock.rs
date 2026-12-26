//! The clock of the active match, and putting a recorded game in its place.
use crate::gameplay_match::stats::clock::GameClock;
use crate::replay::playback::Clock;
use crate::{AppState, Config, GameplayService};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::time::Instant;

impl AppState {
    pub async fn run_ticks(self) {
        let mut due = GameClock::new(self.tick_period);
        // Behind the clock, a tick's delivery overlaps the next tick.
        let mut behind = false;
        loop {
            // Each world is paced at its own rate (`Config::pace_hz`); a new
            // match, resumed save or demo may change it.
            let current = self.gameplay.read().await.clone();
            let hz = Config::pace_hz(current.tick_hz().await);
            let period = Duration::from_secs_f64(1.0 / (f64::from(hz) * current.speed()));
            let clock = if current.stands() {
                Clock::Wait
            } else {
                current.clock().await
            };
            let unpaced = matches!(clock, Clock::Step { unpaced: true });
            let scheduled = if unpaced {
                tokio::task::yield_now().await;
                Instant::now()
            } else {
                due.next(current.world_id(), period).await
            };
            let started = Instant::now();
            if let Some(world) = self.world.write().await.as_mut() {
                world.advance();
            }
            let gameplay = self.gameplay.read().await.clone();
            // Another match may have started while this one's clock waited.
            let replaced = gameplay.world_id() != current.world_id();
            if replaced || gameplay.stands() || matches!(clock, Clock::Wait) {
                gameplay.settle_paused().await;
                due.settle(scheduled, true);
                behind = false;
                continue;
            }
            // A recorded game reads its next orders before each step, so its
            // delivery never overlaps the next one.
            let recorded = matches!(clock, Clock::Step { .. });
            let next = (!recorded).then(|| (scheduled + period).into_std());
            gameplay.tick_overlapped(behind && !recorded, next).await;
            if recorded {
                gameplay.check_playback().await;
            }
            behind = scheduled.elapsed() >= period;
            self.observe_tick(&gameplay, scheduled, started).await;
            if unpaced {
                due.start_over();
            } else {
                due.settle(scheduled, false);
            }
        }
    }

    /// Plays the recorded game of `folder` in place of the current match, from its start or
    /// (`from_save`) from the last save before `tick`, up to `tick` at once, at the current speed and
    /// pause. Its pages connect again by themselves.
    pub async fn play_recorded_game(
        &self,
        folder: &Path,
        tick: u64,
        from_save: bool,
    ) -> Result<(), String> {
        let packages = self
            .map_package_directory
            .as_deref()
            .ok_or("this server has no map packages")?;
        let service = if from_save {
            GameplayService::from_save_of_recorded_game(folder, packages, tick).await
        } else {
            GameplayService::from_recorded_game(folder, packages).await
        }
        .map_err(|error| error.to_string())?;
        service.play_to(tick);
        {
            let current = self.gameplay.read().await;
            service.set_paused(current.paused());
            service.set_speed((current.speed() * 100.0).round() as u32);
        }
        let world_id = service.world_id();
        let previous = std::mem::replace(&mut *self.gameplay.write().await, service);
        previous.retire(world_id).await;
        self.generation.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
