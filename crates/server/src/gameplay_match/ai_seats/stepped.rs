//! The headless game score and arena control the AI inputs to the match. It advances the same seat and dispatch code explicitly by game
//! tick, so separate benchmark runs can compare worker counts. All waiting
//! happens in this caller, before it invokes the gameplay tick.
use super::driver::{Messages, Seat, dispatch};
use crate::{AppState, GameplayService, maps::SeatTerrain};
use rayon::prelude::*;
use std::collections::BTreeSet;

/// How a failure names its seat. `make ai-games` reads "(candidate N)" back to
/// blame only that candidate (`ai_games/runner.rs`).
pub(crate) fn seat_label(session: u64, index: usize) -> String {
    format!("seat {session} (candidate {index})")
}

pub(crate) struct SteppedSeats {
    seats: Vec<Seat>,
    failure: Option<String>,
    pub(crate) decision_wall: Option<std::time::Duration>,
    chunks: SeatTerrain,
    // A decision from view k provides input for tick k + 2.
    next: Vec<(u64, Messages)>,
    following: Vec<(u64, Messages)>,
}

impl SteppedSeats {
    pub(crate) async fn new(state: &AppState, game: &GameplayService) -> Self {
        Self::with_candidates(state, game, None, false).await
    }

    pub(crate) async fn with_candidates(
        state: &AppState,
        game: &GameplayService,
        candidates: Option<&[aoe_ai::Config]>,
        record: bool,
    ) -> Self {
        let mut seats = Vec::new();
        for (index, info) in game
            .slot_infos()
            .await
            .into_iter()
            .filter(|slot| !slot.human)
            .enumerate()
        {
            let record = record && index == 0;
            let seat = match candidates {
                Some(configs) => {
                    Seat::connect(game, info, true, configs[index].clone(), record).await
                }
                None => Seat::chosen(game, info, true, record).await,
            };
            if let Some(mut seat) = seat {
                seat.index = index;
                seats.push(seat);
            }
        }
        Self {
            seats,
            failure: None,
            decision_wall: None,
            chunks: SeatTerrain::new(state, game).await,
            next: Vec::new(),
            following: Vec::new(),
        }
    }

    pub(in crate::gameplay_match) fn probe(&self) -> Option<&super::Probe> {
        self.seats.iter().find_map(|seat| seat.probe.as_deref())
    }

    /// Seats without an order and without a progress check for `limit` ticks, as (session,
    /// player, candidate index). The caller reads each realm and passes it to `still_idle`.
    pub(crate) fn quiet_seats(
        &self,
        now: u64,
        limit: u64,
    ) -> Vec<(u64, aoe_core::PlayerId, usize)> {
        self.seats
            .iter()
            .filter(|seat| seat.program.is_none())
            .filter(|seat| {
                now.saturating_sub(seat.last_command_tick.max(seat.progress_tick)) >= limit
            })
            .map(|seat| (seat.session, seat.player, seat.index))
            .collect()
    }

    /// Keeps the quiet seats whose realm `signals` (`result::progress`) did not change since the
    /// last check. A changed realm is working through its Stewards: it restarts the window.
    pub(crate) fn still_idle(
        &mut self,
        now: u64,
        signals: &[(aoe_core::PlayerId, [u64; 8])],
        quiet: Vec<(u64, aoe_core::PlayerId, usize)>,
    ) -> Vec<(u64, aoe_core::PlayerId, usize)> {
        quiet
            .into_iter()
            .filter(|(session, player, _)| {
                let Some(seat) = self.seats.iter_mut().find(|seat| seat.session == *session) else {
                    return true;
                };
                let seen = signals.iter().find(|(p, _)| p == player).map(|(_, s)| *s);
                let moved = seen.is_some() && seat.progress != seen;
                if moved {
                    seat.progress = seen;
                    seat.progress_tick = now;
                }
                !moved
            })
            .collect()
    }

    /// Plays the seats by programs of their own from now on, one per AI seat in slot order.
    pub(crate) async fn run_programs(
        &mut self,
        game: &GameplayService,
        programs: &[super::SeatProgram],
    ) -> Result<(), String> {
        if programs.len() != self.seats.len() {
            return Err("expected one program per AI seat".to_owned());
        }
        {
            let mut world = game.world.write().await;
            for (i, seat) in self.seats.iter().enumerate() {
                for other in &self.seats[..i] {
                    if programs[seat.index].related(&programs[other.index]) {
                        world.introduce(seat.player, other.player);
                    }
                }
            }
        }
        let barred: Vec<BTreeSet<_>> = self
            .seats
            .iter()
            .map(|seat| {
                let others = self.seats.iter().filter(|o| o.player != seat.player);
                others
                    .filter(|o| programs[seat.index].barred_from(&programs[o.index]))
                    .map(|o| o.player)
                    .collect()
            })
            .collect();
        for (seat, barred) in self.seats.iter_mut().zip(barred) {
            seat.run_program(game, &programs[seat.index], barred)
                .await?;
        }
        Ok(())
    }

    /// What each seat program did so far, in slot order.
    pub(crate) fn program_reports(&self) -> Vec<super::SeatReport> {
        let mut reports: Vec<_> = self
            .seats
            .iter()
            .filter_map(|s| s.program_report())
            .collect();
        reports.sort_unstable_by_key(|report| report.player);
        reports
    }

    pub(crate) fn len(&self) -> usize {
        self.seats.len()
    }

    #[cfg(test)]
    pub(crate) fn fail_first_decision(&mut self) -> u64 {
        self.seats[0].fail_decision = true;
        self.seats[0].session
    }

    pub(crate) fn check_failure(&self) -> Result<(), String> {
        self.failure
            .as_ref()
            .map_or(Ok(()), |error| Err(error.clone()))
    }

    pub(crate) async fn before_tick(&mut self, game: &GameplayService) -> Result<(), String> {
        self.check_failure()?;
        let mut sent = false;
        for (session, messages) in std::mem::take(&mut self.next) {
            sent |= !messages.is_empty();
            dispatch(game, session, messages).await;
        }
        if sent {
            game.settle_preparation().await;
        }
        std::mem::swap(&mut self.next, &mut self.following);
        let tick = game.tick_and_units().await.0;
        let mut due = Vec::new();
        let mut index = 0;
        while index < self.seats.len() {
            let seat = &self.seats[index];
            if (tick + seat.session).is_multiple_of(seat.period) {
                let mut seat = self.seats.swap_remove(index);
                let loaded = seat.loaded_chunks(true).await;
                let observation = game.ai_seats.take(seat.session);
                due.push((seat, loaded, observation));
            } else {
                index += 1;
            }
        }
        if due.is_empty() {
            return Ok(());
        }
        let limit = self.decision_wall;
        let stats = game.ai_seats.stats.clone();
        // A failed batch owns the removed seats. Never resume this match without them.
        let decided =
            crate::gameplay::probe::handoff::blocking("stepped_ai", due.len(), move || {
                let decisions = due.into_par_iter().map(|(mut seat, loaded, observation)| {
                    let mut exceeded = None;
                    let round = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        seat.think(loaded, observation, |seat| {
                            let start = std::time::Instant::now();
                            let messages = seat.timed_decision(&stats);
                            let took = start.elapsed();
                            exceeded = limit.filter(|wall| took > *wall).map(|_| took);
                            messages
                        })
                    }))
                    .map_err(|panic| {
                        if panic.is::<aoe_ai::sdk_view::QueryLimitExceeded>() {
                            return format!("AI seat {} SDK query ceiling exceeded", seat.session);
                        }
                        let reason = panic
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| panic.downcast_ref::<&str>().copied())
                            .unwrap_or("unknown panic");
                        format!(
                            "AI {} decision panicked: {reason}",
                            seat_label(seat.session, seat.index)
                        )
                    })?;
                    if let Some(took) = exceeded {
                        return Err(format!(
                            "AI {} decision wall limit exceeded ({} ms)",
                            seat_label(seat.session, seat.index),
                            took.as_millis()
                        ));
                    }
                    Ok((seat, round))
                });
                aoe_simulation::workers::collect(decisions, 1)
                    .into_iter()
                    .collect::<Result<Vec<_>, String>>()
            })
            .await
            .map_err(|error| format!("stepped AI decision worker failed: {error}"))
            .flatten()
            .inspect_err(|error| self.failure = Some(error.clone()))?;
        for (mut seat, round) in decided {
            seat.take_over(game, true).await;
            // A terrain subscription is not an order. Decisions here use the
            // pre-tick view and count towards the tick about to complete.
            if round.messages.iter().any(|message| {
                !matches!(
                    message,
                    aoe_protocol::GameplayClientMessage::Subscribe { .. }
                )
            }) {
                seat.last_command_tick = tick + 1;
            }
            seat.fetch(&self.chunks, game, round.wanted);
            self.following.push((seat.session, round.messages));
            self.seats.push(seat);
        }
        self.following.sort_unstable_by_key(|(session, _)| *session);
        Ok(())
    }
}
