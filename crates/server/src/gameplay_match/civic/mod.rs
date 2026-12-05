use crate::{AppState, GameplayService, maps::controller_token};
use aoe_core::{EntityId, PlayerId, TileRect};
use aoe_simulation::{
    BriefingCard, CivicCard, FEED_ALERTS, FeedReport, IntelContact, REPORTS_PER_RANK,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

static READERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(8);

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/match/offices/{headquarters}", get(report))
        .route("/match/intelligence", get(intelligence))
        .route("/match/office-reports", get(feed))
        .route("/match/office-briefing/{actor}", get(briefing))
}

async fn report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(headquarters): Path<u32>,
) -> Result<Json<Vec<CivicCard>>, StatusCode> {
    let _reader = READERS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let (service, player) = controller(&state, &headers).await?;
    let world = service
        .world
        .try_read()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    world
        .civic_cards(player, EntityId(headquarters))
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[derive(Deserialize)]
struct FeedCursor {
    #[serde(default)]
    after: u64,
}

#[derive(Serialize)]
struct OfficeReports {
    hz: u32,
    rank_limit: usize,
    alert_limit: usize,
    entries: Vec<FeedReport>,
}

async fn feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(cursor): Query<FeedCursor>,
) -> Result<Json<OfficeReports>, StatusCode> {
    let _reader = READERS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let (service, player) = controller(&state, &headers).await?;
    let world = service
        .world
        .try_read()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Json(OfficeReports {
        hz: world.config().tick_hz,
        rank_limit: REPORTS_PER_RANK,
        alert_limit: FEED_ALERTS,
        entries: world.office_feed(player, cursor.after),
    }))
}

#[derive(Serialize)]
struct OfficeBriefing {
    hz: u32,
    cards: Vec<BriefingCard>,
}

async fn briefing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(actor): Path<u32>,
) -> Result<Json<OfficeBriefing>, StatusCode> {
    let _reader = READERS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let (service, player) = controller(&state, &headers).await?;
    let world = service
        .world
        .try_read()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Json(OfficeBriefing {
        hz: world.config().tick_hz,
        cards: world.office_briefing(player, EntityId(actor)),
    }))
}

#[derive(Deserialize)]
struct MapView {
    x: i32,
    y: i32,
    radius: i32,
}

#[derive(Serialize)]
struct MapSightings {
    tick: u64,
    hz: u32,
    contacts: Vec<IntelContact>,
}

async fn intelligence(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(view): Query<MapView>,
) -> Result<Json<MapSightings>, StatusCode> {
    let _reader = READERS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let (service, player) = controller(&state, &headers).await?;
    let world = service
        .world
        .try_read()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let config = world.config();
    if !(0..config.width_tiles).contains(&view.x)
        || !(0..config.height_tiles).contains(&view.y)
        || !(1..=config.width_tiles.max(config.height_tiles)).contains(&view.radius)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let area = TileRect::from_xywh(
        view.x - view.radius,
        view.y - view.radius,
        2 * view.radius + 1,
        2 * view.radius + 1,
    )
    .clamp(config.width_tiles, config.height_tiles);
    let mut contacts = world.civic_intelligence(player, area).contacts;
    contacts.sort_unstable_by_key(|contact| {
        (
            Reverse(contact.seen),
            Reverse(contact.size),
            contact.at,
            contact.kind,
            contact.player,
        )
    });
    Ok(Json(MapSightings {
        tick: world.tick().0,
        hz: config.tick_hz,
        contacts,
    }))
}

async fn controller(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(GameplayService, PlayerId), StatusCode> {
    let token = controller_token(headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let service = state.gameplay.read().await.clone();
    let player = service
        .slots
        .iter()
        .find(|slot| slot.human && crate::gameplay_transport::same_token(slot.token, token))
        .ok_or(StatusCode::UNAUTHORIZED)?
        .player;
    Ok((service, player))
}
