use super::*;
use axum::{
    Json,
    extract::State as App,
    http::{HeaderMap, StatusCode},
};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Audience {
    seat: String,
    text: String,
    share: Option<u8>,
    approve: Option<u64>,
    cancel: Option<u64>,
    release: Option<u64>,
}

pub(crate) async fn audience(
    App(app): App<crate::AppState>,
    headers: HeaderMap,
    Json(req): Json<Audience>,
) -> Result<Json<Value>, StatusCode> {
    let token = crate::maps::controller_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let game = app.gameplay.read().await.clone();
    let player = game
        .slots
        .iter()
        .find(|s| s.human && crate::gameplay_transport::same_token(s.token, token))
        .ok_or(StatusCode::FORBIDDEN)?
        .player;
    if req.text.len() > 1024 || req.share.is_some_and(|n| n > 100) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if MODEL.get().is_none() || game.playback().is_some() {
        return Ok(Json(json!({"available":false,"seats":{}})));
    }
    let w = game.world.read().await;
    let mut state = game.council.lock();
    let realm = state.realms.entry(player).or_default();
    realm.sync(&w, player);
    let mut seats = BTreeMap::new();
    for (name, s) in &mut realm.seats {
        if req.seat == *name || req.seat == "All" {
            if !req.text.trim().is_empty() {
                let line = format!("King: {}", req.text);
                push(&mut s.inbox, line.clone());
                push(&mut s.history, line);
            }
            if req.seat == *name {
                if let Some(share) = req.share {
                    s.requested_share = Some(share);
                }
                if let Some(id) = req.cancel {
                    s.cancel(id);
                }
                for o in &mut s.orders {
                    if req.approve == Some(o.id) && o.status == "asks" {
                        o.approved = true;
                        o.status = "queued".into();
                    }
                    if req.release == Some(o.id) && o.status == "held by the King" {
                        realm.held.remove(&o.actor);
                        o.status = "queued".into();
                    }
                }
            }
        }
        // Tile positions belong to the controller alone, never to the model ledger.
        let mut orders = s.ledger();
        for (row, order) in orders.iter_mut().zip(&s.orders) {
            if let Some(at) = order.target {
                row["target"] = json!([at.x, at.y]);
            }
        }
        seats.insert(
            name,
            json!({
                "occupant": s.occupant.map(|id| id.0),
                "speaking": w.tick().0 < s.speaking_until,
                "busy": s.busy, "absent": s.absent, "history": s.history,
                "orders": orders, "managers": s.managers,
                "share": s.requested_share.unwrap_or(s.share), "spent": s.spent
            }),
        );
    }
    Ok(Json(
        json!({"available":true,"stock":view::funds(&w,player),"seats":seats}),
    ))
}
