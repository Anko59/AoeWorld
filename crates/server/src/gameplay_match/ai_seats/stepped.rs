//! The headless game score and arena control the AI inputs to the match. It advances the same seat and dispatch code explicitly by game
//! tick, so separate benchmark runs can compare worker counts. All waiting
//! happens in this caller, before it invokes the gameplay tick.
use super::driver::{Messages, Seat, dispatch};
use crate::{AppState, GameplayService, maps::SeatTerrain};
use rayon::prelude::*;

pub(crate) struct SteppedSeats {
    seats: Vec<Seat>,
    chunks: SeatTerrain,
    period: u64,
    // A decision from view k provides input for tick k + 2.
    next: Vec<(u64, Messages)>,
    following: Vec<(u64, Messages)>,
}

impl SteppedSeats {
    pub(crate) async fn new(state: &AppState, game: &GameplayService) -> Self {
        let period = crate::gameplay::observation_period(game.tick_hz().await);
        let mut seats = Vec::new();
        for info in game
            .slot_infos()
            .await
            .into_iter()
            .filter(|slot| !slot.human)
        {
            if let Some(seat) = Seat::connect(game, info, true).await {
                seats.push(seat);
            }
        }
        Self {
            seats,
            chunks: SeatTerrain::new(state, game).await,
            period,
            next: Vec::new(),
            following: Vec::new(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.seats.len()
    }

    pub(crate) async fn before_tick(&mut self, game: &GameplayService) {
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
        let period = self.period;
        let mut index = 0;
        while index < self.seats.len() {
            if (tick + self.seats[index].session).is_multiple_of(period) {
                let mut seat = self.seats.swap_remove(index);
                let loaded = seat.loaded_chunks(true).await;
                let observation = game.ai_seats.take(seat.session);
                due.push((seat, loaded, observation));
            } else {
                index += 1;
            }
        }
        if due.is_empty() {
            return;
        }
        let stats = game.ai_seats.stats.clone();
        let Ok(decided) = tokio::task::spawn_blocking(move || {
            due.into_par_iter()
                .map(|(mut seat, loaded, observation)| {
                    let round = seat.think(loaded, observation, |seat| seat.decide(&stats));
                    (seat, round)
                })
                .collect::<Vec<_>>()
        })
        .await
        else {
            tracing::error!("the stepped Rust AI decision worker failed");
            return;
        };
        for (mut seat, round) in decided {
            seat.fetch(&self.chunks, game, round.wanted);
            self.following.push((seat.session, round.messages));
            self.seats.push(seat);
        }
        self.following.sort_unstable_by_key(|(session, _)| *session);
    }
}
