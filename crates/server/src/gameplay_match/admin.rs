//! Token-protected, on-demand observations of the active game.
use super::authorize;
use crate::AppState;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::Value;

pub(crate) mod access;
pub(crate) mod client_perf;
pub(crate) mod spectate;
mod summary;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .merge(access::routes())
        .route("/admin/match", get(match_state))
        .route("/admin/match/players/{id}", get(player_state))
        .route("/admin/perf", get(perf))
        .route("/spectate", get(spectate::report))
        .route("/spectate/seek", post(spectate::seek))
        .route(
            "/client/perf",
            post(client_perf::receive).layer(axum::extract::DefaultBodyLimit::max(4096)),
        )
}

type Error = (StatusCode, String);

pub(super) async fn match_state(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, Error> {
    authorize(&state, &headers)?;
    let service = state.gameplay.read().await.clone();
    let seats = service.slot_infos().await;
    let tick_hz = service.tick_hz().await;
    let world = service.world.read().await;
    let mut report = summary::match_state(&world, &seats, tick_hz);
    drop(world);
    // The Python hosts are programs of their own: the server does not know their AI.
    if state.ai_runtime == crate::AiRuntime::Rust {
        summary::name_ai(&mut report, &service.ai_choices());
    }
    report["telemetry"] = state.latest_match_telemetry(&service).await;
    Ok(Json(report))
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    offset: usize,
    #[serde(default = "default_limit")]
    limit: usize,
}
fn default_limit() -> usize {
    100
}

async fn player_state(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<u16>,
    Query(page): Query<Page>,
) -> Result<Json<Value>, Error> {
    authorize(&state, &headers)?;
    if !(1..=500).contains(&page.limit) {
        return Err((
            StatusCode::BAD_REQUEST,
            "limit must be between 1 and 500".into(),
        ));
    }
    let service = state.gameplay.read().await.clone();
    let seats = service.slot_infos().await;
    let world = service.world.read().await;
    if !seats.iter().any(|s| s.player.0 == id)
        && world.player_economy(aoe_core::PlayerId(id)).is_none()
    {
        return Err((StatusCode::NOT_FOUND, "unknown player".into()));
    }
    Ok(Json(summary::player_state(
        &world,
        aoe_core::PlayerId(id),
        page.offset,
        page.limit,
    )))
}

async fn perf(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Value>, Error> {
    authorize(&state, &headers)?;
    let mut report = state.tick_stats.summary(state.tick_period);
    let service = state.gameplay.read().await.clone();
    report["clients"] = state.client_perf.lock().await.recent(service.world_id());
    report["rust_ai"] = service.rust_ai_perf();
    report["kingdom_history"] = service.history.diagnostics();
    let terrain = state.terrain_cache.lock().await.usage();
    let host = crate::gameplay::probe::memory::HostStorage {
        terrain_cache_bytes: terrain.resident_bytes,
        static_files_bytes: state.static_files.storage_bytes(),
        tick_history_bytes: state.tick_stats.storage_bytes(),
        minimap_cache_bytes: state.minimaps.storage_bytes(),
        environment_pages_bytes: state.page_residencies.read().await.storage_bytes(),
    };
    report["gameplay_memory"] =
        serde_json::to_value(service.admin_memory(host).await).map_err(internal)?;
    report["terrain_cache"] = serde_json::to_value(terrain).map_err(internal)?;
    report["snapshot_store"] =
        serde_json::to_value(crate::map_store::navigation::snapshot_usage()).map_err(internal)?;
    Ok(Json(report))
}
fn internal(error: serde_json::Error) -> Error {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}
