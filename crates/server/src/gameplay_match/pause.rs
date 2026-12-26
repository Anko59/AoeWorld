//! Pause: the person stops the match clock from the game menu. The server
//! stops stepping the match, so AI processes get no frames and their orders
//! only fill their bounded queues; nothing advances until the person resumes.
use super::skirmish;
use crate::{AppState, GameplayService};
use axum::{Json, extract::State, http::HeaderMap, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;

impl GameplayService {
    /// Whether the match clock is stopped.
    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    /// How fast the clock runs this match; 1 is the match's own rate.
    pub fn speed(&self) -> f64 {
        f64::from(self.speed.load(Ordering::Acquire)) / 100.0
    }

    /// Sets the speed in percent, within a twentieth, for films drawn in software, and [`FASTEST`].
    pub fn set_speed(&self, percent: u32) {
        let percent = percent.clamp(5, FASTEST);
        self.speed.store(percent, Ordering::Release);
    }

    /// The rate the match's world steps at; the clock paces it from this.
    pub async fn tick_hz(&self) -> u32 {
        self.world.read().await.config().tick_hz
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PauseRequest {
    paused: bool,
}

#[derive(Serialize)]
struct PauseState {
    paused: bool,
}

/// Fastest clock, percent of the match's own rate. The server steps as fast as
/// it can when it cannot keep this up.
const FASTEST: u32 = 3_200;

impl GameplayService {
    /// The clock belongs to the person of the match and to the admin panel; a match without one (AIs
    /// among themselves, a recorded game) to whoever watches it.
    pub(crate) async fn clock_is_a_persons(&self) -> bool {
        self.playback().is_none() && self.slot_infos().await.iter().any(|slot| slot.human)
    }
}

/// Whether this request may pause the match and change its speed.
pub(super) async fn may_set_clock(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, String)> {
    let service = state.gameplay.read().await.clone();
    if service.clock_is_a_persons().await && super::authorize(state, headers).is_err() {
        skirmish::authorize(state, headers).await?;
    }
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Speed {
    percent: u32,
}

/// `POST /match/speed`: runs the match slower or faster.
async fn set_speed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<Speed>,
) -> Result<Json<Speed>, (StatusCode, String)> {
    may_set_clock(&state, &headers).await?;
    let service = state.gameplay.read().await.clone();
    service.set_speed(request.percent);
    let percent = (service.speed() * 100.0).round() as u32;
    tracing::info!(percent, "match speed changed");
    Ok(Json(Speed { percent }))
}

/// `POST /match/pause`: the human player pauses or resumes their match.
async fn set_pause(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<PauseRequest>,
) -> Result<Json<PauseState>, (StatusCode, String)> {
    may_set_clock(&state, &headers).await?;
    let service = state.gameplay.read().await.clone();
    service.set_paused(request.paused);
    tracing::info!(paused = request.paused, "match pause changed");
    Ok(Json(PauseState {
        paused: request.paused,
    }))
}

pub(super) fn routes() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/match/pause", axum::routing::post(set_pause))
        .route("/match/speed", axum::routing::post(set_speed))
}
