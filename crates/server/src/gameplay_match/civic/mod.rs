use crate::{AppState, maps::controller_token};
use aoe_core::EntityId;
use aoe_simulation::CivicCard;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};

static READERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(8);

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/match/offices/{headquarters}", get(report))
}

async fn report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(headquarters): Path<u32>,
) -> Result<Json<Vec<CivicCard>>, StatusCode> {
    let token = controller_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let _reader = READERS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let service = state.gameplay.read().await.clone();
    let player = service
        .slots
        .iter()
        .find(|slot| slot.human && crate::gameplay_transport::same_token(slot.token, token))
        .ok_or(StatusCode::UNAUTHORIZED)?
        .player;
    let world = service
        .world
        .try_read()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    world
        .civic_cards(player, EntityId(headquarters))
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}
