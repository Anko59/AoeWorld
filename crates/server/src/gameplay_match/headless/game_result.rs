//! Playing a headless match to its result (`game_result.rs` in `gameplay_match`), and the tiny
//! packages such matches are played on.
use super::{HeadlessError, HeadlessMatch};
use crate::gameplay_match::ai_seats::{SeatProgram, SeatReport, seat_label};
use crate::gameplay_match::result::{GameResult, ResultLog};
use crate::map_store;
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};
use std::{path::Path, time::Duration};

/// Reads a completed tick, outside its timing and before the next tick overwrites its counters.
type TickObserver<'a> = &'a mut (dyn FnMut(&aoe_simulation::GameWorld, Duration) + Send);

impl HeadlessMatch {
    /// One census for the nightly league. The scripted spectator plays but
    /// does not compete. Keep every other original slot, including defeats.
    pub async fn league_sample(&self) -> GameResult {
        let players = self
            .gameplay
            .slot_infos()
            .await
            .into_iter()
            .filter(|s| !s.human)
            .map(|s| s.player)
            .collect();
        let mut log = ResultLog::new(self.gameplay.tick_hz().await, players);
        log.saved_combat.clone_from(&self.saved_combat);
        self.observe_result(&mut log).await;
        let mut result = log.finish();
        result.winners.retain(|&id| id != 0);
        result
    }

    /// Hands every AI seat to a program of its own before the first tick, in slot order.
    pub async fn run_seat_programs(&self, programs: &[SeatProgram]) -> Result<(), HeadlessError> {
        self.seats
            .lock()
            .await
            .run_programs(&self.gameplay, programs)
            .await
            .map_err(HeadlessError)
    }

    /// What each seat program did so far, in slot order. Empty for built-in seats.
    pub async fn seat_reports(&self) -> Vec<SeatReport> {
        self.seats.lock().await.program_reports()
    }

    /// Seat programs that neither forfeited nor were eliminated; `None` without programs.
    async fn contenders(&self, log: &ResultLog) -> Option<usize> {
        let reports = self.seat_reports().await;
        let out: Vec<u16> = log.eliminated().collect();
        (!reports.is_empty()).then(|| {
            reports
                .iter()
                .filter(|seat| seat.forfeit.is_none() && !out.contains(&seat.player))
                .count()
        })
    }

    /// A square procedural package of `side_tiles` tiles (the map the match-bench builds), stored
    /// in `directory` as `<hash>.json`: returns its hash. The same side and seed give the same hash.
    pub fn store_square_package(
        directory: &Path,
        side_tiles: u32,
        seed: u64,
    ) -> Result<String, HeadlessError> {
        let request = MapRequest {
            center_latitude_e7: 466_000_000,
            center_longitude_e7: 25_000_000,
            // Compression 30:1 with 60 meters a tile makes `side_tiles` tiles per side exactly.
            requested_side_meters: u64::from(side_tiles) * 2 * 30,
            compression: Ratio::new(30, 1).map_err(|error| HeadlessError(error.to_string()))?,
            seed,
            ..MapRequest::default()
        };
        let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new())
            .map_err(|error| HeadlessError(error.to_string()))?;
        map_store::persist_cancelled(Some(directory), &package, &|| false)
            .map_err(|error| HeadlessError(error.to_string()))?;
        Ok(package.content_hash_hex())
    }

    /// Plays the match until a seat decides it or the world reaches `cap_ticks`, sampling every
    /// `sample_ticks` ticks. The wall limit applies to each AI call.
    /// Completed decisions are also charged together after each tick. Seats with a program of
    /// their own are never idle: they forfeit, and the match ends once one contender is left.
    pub async fn play_to_result(
        &self,
        cap_ticks: u64,
        sample_ticks: u64,
        idle_minutes: u32,
        max_decisions: u64,
        decision_wall: std::time::Duration,
    ) -> Result<GameResult, HeadlessError> {
        self.play_observed(
            cap_ticks,
            sample_ticks,
            idle_minutes,
            max_decisions,
            decision_wall,
            None,
        )
        .await
    }

    /// The same result loop with an optional read-only stage observer.
    pub async fn play_observed(
        &self,
        cap_ticks: u64,
        sample_ticks: u64,
        idle_minutes: u32,
        max_decisions: u64,
        decision_wall: Duration,
        mut observer: Option<TickObserver<'_>>,
    ) -> Result<GameResult, HeadlessError> {
        // A retry can already be at its tick cap and skip the decision loop.
        self.seats
            .lock()
            .await
            .check_failure()
            .map_err(HeadlessError)?;
        let sample_ticks = sample_ticks.max(1);
        let tick_hz = self.gameplay().tick_hz().await;
        let idle_ticks = u64::from(idle_minutes) * 60 * u64::from(tick_hz);
        self.seats.lock().await.decision_wall = Some(decision_wall);
        let players: Vec<_> = self
            .gameplay()
            .slot_infos()
            .await
            .into_iter()
            .map(|slot| slot.player)
            .collect();
        let mut log = ResultLog::new(tick_hz, players.clone());
        self.observe_result(&mut log).await;
        loop {
            let (now, _) = self.gameplay().tick_and_units().await;
            if now >= cap_ticks || log.decided() {
                break;
            }
            let started = observer.as_ref().map(|_| std::time::Instant::now());
            self.tick().await?;
            if let (Some(observe), Some(start)) = (&mut observer, started) {
                let elapsed = start.elapsed();
                self.gameplay()
                    .inspect_scale_world(|world| observe(world, elapsed))
                    .await;
            }
            let (now, _) = self.gameplay().tick_and_units().await;
            if self.gameplay().ai_seats.decisions() > max_decisions {
                return Err(HeadlessError("AI decision limit exceeded".into()));
            }
            if now % sample_ticks == 0 {
                self.observe_result(&mut log).await;
                // Seat programs play on past an idle or failed one: it loses, the game does not.
                if self.contenders(&log).await.is_some_and(|left| left < 2) {
                    break;
                }
            }
            let quiet = self.seats.lock().await.quiet_seats(now, idle_ticks);
            // A quiet seat is idle only if its realm made no progress either: Stewards run the
            // economy without orders for minutes (#2413). Read the world only then.
            let quiet = if quiet.is_empty() {
                quiet
            } else {
                let signals = self
                    .gameplay()
                    .inspect_scale_world(|world| {
                        crate::gameplay_match::result::progress(world, &players)
                    })
                    .await;
                self.seats.lock().await.still_idle(now, &signals, quiet)
            };
            // An eliminated seat has nothing to order: only living seats can be idle.
            let session = if quiet.is_empty() {
                None
            } else {
                let living = self
                    .gameplay()
                    .inspect_scale_world(|world| {
                        crate::gameplay_match::result::living(world, &players, tick_hz)
                    })
                    .await;
                quiet
                    .into_iter()
                    .filter(|(_, player, _)| living.contains(player))
                    .map(|(session, _, index)| (session, index))
                    .min()
            };
            if let Some((session, index)) = session {
                return Err(HeadlessError(format!(
                    "{} idle for {idle_ticks} ticks",
                    seat_label(session, index)
                )));
            }
        }
        self.observe_result(&mut log).await;
        Ok(log.finish())
    }

    async fn observe_result(&self, log: &mut ResultLog) {
        self.gameplay()
            .inspect_scale_world(|world| log.observe(world))
            .await;
    }
}
