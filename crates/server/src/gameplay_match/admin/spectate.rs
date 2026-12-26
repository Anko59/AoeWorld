//! `GET /spectate`: what a spectator's panel shows of every player: score,
//! resources, armies, where the fights are. One table is made for all
//! spectators at most every [`KEPT`], so watchers cost the match no more.
use super::{Error, summary};
use crate::gameplay_match::{authorize, pause::may_set_clock};
use crate::{AppState, GameplayService};
use aoe_core::{FIXED_SUBUNITS_PER_TILE, PlayerId};
use aoe_simulation::{GameWorld, UnitKind, UnitTask};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const KEPT: Duration = Duration::from_secs(2);
/// Side of the squares fights are counted in, tiles.
const FIGHT_TILES: i32 = 48;

/// The last table and when it was made.
#[derive(Default)]
pub(crate) struct Kept(Option<(Instant, u64, Value)>);

/// The colour the asker plays in, by its place among the eight: the others are
/// shown as they see them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Viewer {
    colour: Option<usize>,
}

/// Every seat's colour as the match's person sees it; one number, `0xrrggbb`.
fn colour_seats(table: &mut Value, service: &GameplayService, viewer: &Viewer) {
    let person = service.slots.iter().find(|slot| slot.human);
    let local = person.map_or(PlayerId(0), |slot| slot.player);
    let number = |[r, g, b]: [u8; 3]| u32::from_be_bytes([0, r, g, b]);
    let slot = viewer.colour.unwrap_or(usize::from(local.0));
    let chosen = aoe_core::PLAYER_COLOURS[slot % 8];
    for player in table["players"].as_array_mut().into_iter().flatten() {
        let id = player["id"].as_u64().and_then(|id| u16::try_from(id).ok());
        if let Some(id) = id {
            let colour = aoe_core::player_colour(PlayerId(id), local, chosen);
            player["colour"] = json!(number(colour));
        }
    }
}

pub(super) async fn report(
    State(state): State<AppState>,
    Query(viewer): Query<Viewer>,
    headers: HeaderMap,
) -> Result<Json<Value>, Error> {
    let service = state.gameplay.read().await.clone();
    if !service.open_to_all() {
        authorize(&state, &headers)?;
    }
    let mut kept = state.spectated.lock().await;
    let fresh = kept
        .0
        .as_ref()
        .filter(|(at, world, _)| at.elapsed() < KEPT && *world == service.world_id());
    let mut table = match fresh {
        Some((_, _, table)) => table.clone(),
        None => {
            let table = table(&service).await?;
            kept.0 = Some((Instant::now(), service.world_id(), table.clone()));
            table
        }
    };
    drop(kept);
    // The AIs are the server's own knowledge: the world does not hold them.
    if state.ai_runtime == crate::AiRuntime::Rust {
        summary::name_ai(&mut table, &service.ai_choices());
    }
    colour_seats(&mut table, &service, &viewer);
    table["recorded"] = json!(service.playback());
    // Whether this page may pause and change speed; outside the shared table.
    table["clock"] = json!(may_set_clock(&state, &headers).await.is_ok());
    table["paused"] = json!(service.paused());
    table["speed_percent"] = json!((service.speed() * 100.0).round());
    Ok(Json(table))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Seek {
    tick: u64,
    /// Shows the note of the map taken by then, and leaves the game where it stands.
    #[serde(default)]
    noted: bool,
    /// Goes on from the last save before that tick: soon there, but only nearly the recorded game.
    #[serde(default)]
    saved: bool,
}

/// `POST /spectate/seek`: shows a recorded game at another tick. Forward, the
/// clock runs there, also while paused; back, it starts again, once at a time.
pub(super) async fn seek(
    State(state): State<AppState>,
    Json(request): Json<Seek>,
) -> Result<StatusCode, Error> {
    let service = state.gameplay.read().await.clone();
    let Some(folder) = service.recorded_folder() else {
        let message = "only a recorded game can be moved through".to_owned();
        return Err((StatusCode::CONFLICT, message));
    };
    if request.noted {
        if !service.stands() {
            let message = "a noted map is shown only while the game is paused".to_owned();
            return Err((StatusCode::CONFLICT, message));
        }
        let read = move || {
            crate::replay::notes::note_at(&folder, request.tick).map_err(|error| error.to_string())
        };
        let note = tokio::task::spawn_blocking(read)
            .await
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
            .map_err(|error| (StatusCode::NOT_FOUND, error))?
            .ok_or((StatusCode::NOT_FOUND, "no note by then".to_owned()))?;
        service.show_note(note).await;
        return Ok(StatusCode::NO_CONTENT);
    }
    let now = service.world.read().await.tick().0;
    let ahead = request.tick >= now;
    let on = if request.saved {
        ahead && crate::replay::save_before(&folder, now, request.tick).is_none()
    } else {
        // What went on from a save is never the recorded game again.
        ahead && !service.playback().is_some_and(|played| played.from_save)
    };
    if on {
        service.play_to(request.tick);
    } else {
        let Some(alone) = service.restart() else {
            let message = "the game is already on its way back".to_owned();
            return Err((StatusCode::CONFLICT, message));
        };
        // A task of its own: a page that leaves does not end it half-way.
        tokio::spawn(async move {
            let _alone = alone;
            let (tick, saved) = (request.tick, request.saved);
            state.play_recorded_game(&folder, tick, saved).await
        })
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn table(service: &GameplayService) -> Result<Value, Error> {
    let seats = service.slot_infos().await;
    let names = service.seat_names();
    let tick_hz = service.tick_hz().await;
    let (world_id, map) = (service.world_id(), service.map_hash());
    let world = service.world.clone().read_owned().await;
    tokio::task::spawn_blocking(move || {
        let mut table = summary::match_state(&world, &seats, tick_hz);
        let scores = world.player_scores(seats.iter().map(|seat| seat.player));
        if let Some(players) = table["players"].as_array_mut() {
            for player in players {
                let id = PlayerId(player["id"].as_u64().unwrap_or_default() as u16);
                player["name"] = json!(names.get(&id));
                let rules = world.civilisation_rules(id);
                player["civ"] = json!(rules.and_then(|rules| rules.name()));
                player["score"] = json!(scores.get(&id));
                player["surrendered_to"] = json!(world.surrendered_to(id).map(|by| by.0));
            }
        }
        table["tick_hz"] = json!(tick_hz);
        table["world"] = json!(format!("{world_id:016x}"));
        table["map_hash"] = json!(map.map(|hash| {
            hash.iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        }));
        table["side"] = json!(world.config().width_tiles);
        (table["armies"], table["fights"]) = armies(&world);
        table
    })
    .await
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
}

/// The Generals with their armies, and the squares with the most fighters.
fn armies(world: &GameWorld) -> (Value, Value) {
    let tiles = |at: i32| f64::from(at) / f64::from(FIXED_SUBUNITS_PER_TILE);
    let mut armies = Vec::new();
    let mut fights = BTreeMap::<(i32, i32), (usize, i64, i64, BTreeMap<u16, usize>)>::new();
    for unit in world.units().filter(|unit| unit.hp > 0) {
        if unit.kind == UnitKind::General
            && let Some(status) = world.general_status(unit.id)
        {
            armies.push((
                status.army_size,
                json!({"general": unit.id.0, "player": unit.player.0, "size": status.army_size,
                       "x": tiles(unit.position.x), "y": tiles(unit.position.y)}),
            ));
        }
        if unit.task == UnitTask::Attacking {
            let tile = unit.position.tile_floor();
            let square = (
                tile.x.div_euclid(FIGHT_TILES),
                tile.y.div_euclid(FIGHT_TILES),
            );
            let fight = fights.entry(square).or_default();
            let size = world.file_size(unit.id);
            fight.0 += size;
            fight.1 += i64::from(unit.position.x) * size as i64;
            fight.2 += i64::from(unit.position.y) * size as i64;
            *fight.3.entry(unit.player.0).or_default() += size;
        }
    }
    armies.sort_by_key(|(size, _)| std::cmp::Reverse(*size));
    let mut fights: Vec<_> = fights.into_values().collect();
    fights.sort_by_key(|(count, ..)| std::cmp::Reverse(*count));
    let middle = |sum: i64, count: usize| {
        sum as f64 / count.max(1) as f64 / f64::from(FIXED_SUBUNITS_PER_TILE)
    };
    (
        armies.into_iter().map(|(_, army)| army).collect(),
        fights
            .into_iter()
            .map(|(count, x, y, players)| {
                json!({"fighters": count, "x": middle(x, count), "y": middle(y, count),
                       "players": players})
            })
            .collect(),
    )
}
