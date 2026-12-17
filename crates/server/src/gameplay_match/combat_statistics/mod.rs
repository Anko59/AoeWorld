//! Viewer-scoped HUD reports. Every request is bounded and authorized with
//! the same controller token as the kingdom history.
use crate::{
    AppState,
    gameplay_transport::{
        combat_reports::{Request, body_limit},
        same_token,
    },
    maps::controller_token,
};
use aoe_core::{EntityId, TileCoord};
use aoe_simulation::{BattleStatistics, CombatRecord, SelectedCombatRecord};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use serde::Serialize;
use std::hash::{DefaultHasher, Hash, Hasher};
use tokio::sync::Semaphore;

const SELECTION_HEADER: &str = "x-aoeworld-selection";
static REPORTS: Semaphore = Semaphore::const_new(16);

#[derive(Serialize)]
struct Report {
    world: String,
    records: Vec<SelectedCombatRecord>,
    deaths: Vec<(EntityId, CombatRecord)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pending_deaths: Vec<EntityId>,
    selected_battle: Option<BattleStatistics>,
    alert_battle: Option<BattleStatistics>,
}

async fn report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(mut request): Json<Request>,
) -> Result<Response, StatusCode> {
    let token = controller_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let service = state.gameplay.read().await.clone();
    let viewer = service
        .slots
        .iter()
        .find(|slot| slot.human && same_token(slot.token, token))
        .ok_or(StatusCode::UNAUTHORIZED)?
        .player;
    let world_id = service.world_id();
    let world = format!("{world_id:016x}");
    if request
        .world
        .as_ref()
        .is_some_and(|requested| *requested != world)
    {
        return Err(StatusCode::CONFLICT);
    }
    let _permit = REPORTS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let (selected, selection_key) = request.select(world_id, viewer)?;
    let report = {
        let game = service.world.read().await;
        if hidden_entity(&selected, |id| game.entity_record_visible(viewer, id)) {
            return Err(StatusCode::NOT_FOUND);
        }
        let limits = game.config();
        let alert = request
            .alert
            .filter(|[x, y]| {
                (0..limits.width_tiles).contains(x) && (0..limits.height_tiles).contains(y)
            })
            .map(|[x, y]| TileCoord::new(x, y));
        Report {
            world,
            records: game.selected_combat_records(viewer, &selected),
            deaths: game.death_combat_records(viewer, &request.fallen),
            pending_deaths: game.pending_combat_deaths(viewer, &request.fallen),
            selected_battle: game.battle_statistics(viewer, &selected, None).pop(),
            alert_battle: alert.and_then(|at| game.battle_statistics(viewer, &[], Some(at)).pop()),
        }
    };
    if state.gameplay.read().await.world_id() != world_id {
        return Err(StatusCode::CONFLICT);
    }
    let body = serde_json::to_vec(&report).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut hash = DefaultHasher::new();
    body.hash(&mut hash);
    let etag = format!("\"{:016x}\"", hash.finish());
    let unchanged = headers
        .get("x-aoeworld-stats-cursor")
        .is_some_and(|last| last == etag.as_str());
    let cache = [
        (header::CACHE_CONTROL, "private, no-store"),
        (header::ETAG, etag.as_str()),
    ];
    let mut response = if unchanged {
        (StatusCode::NO_CONTENT, cache).into_response()
    } else {
        (cache, [(header::CONTENT_TYPE, "application/json")], body).into_response()
    };
    if let Some(key) = selection_key {
        response.headers_mut().insert(SELECTION_HEADER, key.into());
    }
    Ok(response)
}

/// A request for one entity the viewer cannot see has no record to give, so
/// it is refused instead of answered with an empty report.
fn hidden_entity(selected: &[EntityId], visible: impl Fn(EntityId) -> bool) -> bool {
    matches!(selected, [id] if !visible(*id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_visible_entity_is_answered_and_a_hidden_one_is_refused() {
        let enemy = EntityId(7);
        assert!(!hidden_entity(&[enemy], |id| id == enemy));
        assert!(hidden_entity(&[enemy], |_| false));
        // Groups are answered with whatever the viewer can see.
        assert!(!hidden_entity(&[enemy, EntityId(8)], |_| false));
        assert!(!hidden_entity(&[], |_| false));
    }
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/match/combat-statistics", post(report))
        .layer(body_limit())
}
