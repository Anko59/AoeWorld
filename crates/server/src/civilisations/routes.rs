use super::{Civilisation, bindings, catalog::MAX_EMBLEM_BYTES};
use crate::AppState;
use aoe_simulation::{Tech, civilisation::CivilisationRules};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::{StatusCode, header},
    routing::get,
};
use serde_json::{Value, json};
use std::io::Read;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/civilisations", get(roster))
        .route("/civilisations/match/{world}", get(active))
        .route(
            "/civilisations/match/rules/{world}/{primary}",
            get(client_rules),
        )
        .route(
            "/civilisations/match/native/{world}/{primary}",
            get(native_content),
        )
        .route("/civilisations/{id}", get(detail))
        .route("/civilisations/{id}/emblem", get(emblem))
}

pub(super) fn identity(civ: &Civilisation) -> Value {
    let summary = civ
        .description
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    json!({
        "id": civ.id,
        "name": civ.name,
        "era": civ.era,
        "summary": summary,
        "emblem": format!("/civilisations/{}/emblem", civ.id),
    })
}

async fn roster(State(state): State<AppState>) -> Json<Vec<Value>> {
    Json(
        state
            .skirmish
            .catalog
            .iter()
            .flat_map(|catalog| catalog.civs.values())
            .map(|(civ, _)| identity(civ))
            .collect(),
    )
}

async fn detail(
    State(state): State<AppState>,
    Path(id): Path<u16>,
) -> Result<Json<Value>, StatusCode> {
    let (civ, _) = state
        .skirmish
        .catalog
        .as_ref()
        .and_then(|catalog| catalog.civs.get(&id))
        .ok_or(StatusCode::NOT_FOUND)?;
    let mut summary = identity(civ);
    summary["description"] = json!(civ.description);
    summary["tree"] = json!(civ.tree);
    Ok(Json(summary))
}

async fn active(
    State(state): State<AppState>,
    Path(world_id): Path<u64>,
) -> Result<Json<Vec<Value>>, StatusCode> {
    let service = state.gameplay.read().await.clone();
    if service.world_id() != world_id {
        return Err(StatusCode::NOT_FOUND);
    }
    let world = service.world.read().await;
    Ok(Json(
        service
            .slots
            .iter()
            .filter_map(|slot| {
                let rules = world.civilisation_rules(slot.player)?;
                let id = rules.id();
                let name = rules.name()?;
                let emblem = state
                    .skirmish
                    .catalog
                    .as_ref()
                    .filter(|catalog| catalog.civs.contains_key(&id))
                    .map(|_| format!("/civilisations/{id}/emblem"));
                Some(json!({
                    "player": slot.player.0, "civilisation": id, "name": name, "emblem": emblem,
                }))
            })
            .collect(),
    ))
}

async fn client_rules(
    State(state): State<AppState>,
    Path((world_id, primary)): Path<(u64, u32)>,
) -> Bytes {
    let service = state.gameplay.read().await.clone();
    if service.world_id() != world_id {
        return Bytes::new();
    }
    let Some(slot) = service
        .slots
        .iter()
        .find(|seat| seat.primary_unit_id.0 == primary)
    else {
        return Bytes::new();
    };
    let world = service.world.read().await;
    let Some(rules) = world.civilisation_rules(slot.player) else {
        return Bytes::new();
    };
    Bytes::from(
        aoe_simulation::browser_content_for(Some(rules))
            .into_iter()
            .flat_map(i32::to_le_bytes)
            .collect::<Vec<_>>(),
    )
}

async fn native_content(
    State(state): State<AppState>,
    Path((world_id, primary)): Path<(u64, u32)>,
) -> Bytes {
    let service = state.gameplay.read().await.clone();
    if service.world_id() != world_id {
        return Bytes::new();
    }
    let Some(slot) = service
        .slots
        .iter()
        .find(|seat| seat.primary_unit_id.0 == primary)
    else {
        return Bytes::new();
    };
    let bytes = {
        let world = service.world.read().await;
        world.native_browser_content(slot.player).map(|mut data| {
            if let Some(rules) = world.civilisation_rules(slot.player)
                && let Some((civ, _)) = state
                    .skirmish
                    .catalog
                    .as_ref()
                    .and_then(|catalog| catalog.civs.get(&rules.id()))
            {
                data.set_research_buttons(research_buttons(civ, rules));
            }
            data
        })
    }
    .map(|data| data.encode())
    .filter(|bytes| bytes.len() <= aoe_simulation::civilisation::MAX_NATIVE_ROSTER_BYTES);
    bytes.map_or_else(Bytes::new, Bytes::from)
}

/// The DE button of every technology, built in or imported, at the building
/// that researches it here.
pub(super) fn research_buttons(civ: &Civilisation, rules: &CivilisationRules) -> Vec<(Tech, u8)> {
    let catalogue = aoe_simulation::civilisation::Catalogue(Some(rules));
    catalogue
        .technologies()
        .filter_map(|row| {
            let tech = row.tech;
            let id = rules
                .imported_research(tech)
                .map(|card| card.native_id)
                .or_else(|| {
                    bindings::TECHS
                        .iter()
                        .find_map(|&(code, id)| (code == tech).then_some(id))
                })?;
            let dat_site = catalogue
                .building(row.building)
                .and_then(|site| site.portrait);
            let locations = &civ.research.get(&id)?.locations;
            let location = locations
                .iter()
                .find(|location| u16::try_from(location.building).ok() == dat_site)
                .or_else(|| locations.iter().find(|location| location.building > 0))?;
            Some((tech, location.button))
        })
        .collect()
}

async fn emblem(
    State(state): State<AppState>,
    Path(id): Path<u16>,
) -> Result<([(header::HeaderName, &'static str); 1], Bytes), StatusCode> {
    let catalog = state
        .skirmish
        .catalog
        .as_ref()
        .ok_or(StatusCode::NOT_FOUND)?;
    let (civ, _) = catalog.civs.get(&id).ok_or(StatusCode::NOT_FOUND)?;
    let path = catalog.emblem_directory.join(&civ.emblem);
    let bytes = tokio::task::spawn_blocking(move || {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(MAX_EMBLEM_BYTES + 1)
            .read_to_end(&mut bytes)?;
        Ok::<_, std::io::Error>(bytes)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::NOT_FOUND)?;
    if bytes.len() as u64 > MAX_EMBLEM_BYTES || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(([(header::CONTENT_TYPE, "image/png")], Bytes::from(bytes)))
}
