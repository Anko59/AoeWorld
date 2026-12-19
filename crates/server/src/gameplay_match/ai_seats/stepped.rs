//! The headless game score and arena control the AI inputs to the match. It advances the same seat and dispatch code explicitly by game
//! tick, so separate benchmark runs can compare worker counts. All waiting
//! happens in this caller, before it invokes the gameplay tick.
use super::driver::{Messages, Seat, dispatch};
use crate::{AppState, GameplayService, maps::SeatTerrain};
use rayon::prelude::*;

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
        Self::with_candidates(state, game, None).await
    }

    pub(crate) async fn with_candidates(
        state: &AppState,
        game: &GameplayService,
        candidates: Option<&[aoe_ai::Config]>,
    ) -> Self {
        let mut seats = Vec::new();
        for (index, info) in game
            .slot_infos()
            .await
            .into_iter()
            .filter(|slot| !slot.human)
            .enumerate()
        {
            let config = candidates
                .map(|configs| configs[index].clone())
                .unwrap_or_default();
            if let Some(seat) = Seat::connect(game, info, true, config).await {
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

    pub(crate) fn idle_session(&self, now: u64, limit: u64) -> Option<u64> {
        self.seats
            .iter()
            .filter(|seat| now.saturating_sub(seat.last_command_tick) >= limit)
            .map(|seat| seat.session)
            .min()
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
        let decided = tokio::task::spawn_blocking(move || {
            due.into_par_iter()
                .map(|(mut seat, loaded, observation)| {
                    let mut exceeded = false;
                    let round = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        seat.think(loaded, observation, |seat| {
                            let start = std::time::Instant::now();
                            let messages = seat.decide(&stats);
                            exceeded = limit.is_some_and(|wall| start.elapsed() > wall);
                            messages
                        })
                    }))
                    .map_err(|panic| {
                        let reason = panic
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| panic.downcast_ref::<&str>().copied())
                            .unwrap_or("unknown panic");
                        format!("AI seat {} decision panicked: {reason}", seat.session)
                    })?;
                    if exceeded {
                        return Err(format!(
                            "AI seat {} decision wall limit exceeded",
                            seat.session
                        ));
                    }
                    Ok((seat, round))
                })
                .collect::<Result<Vec<_>, String>>()
        })
        .await
        .map_err(|error| format!("stepped AI decision worker failed: {error}"))
        .flatten()
        .inspect_err(|error| self.failure = Some(error.clone()))?;
        for (mut seat, round) in decided {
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
