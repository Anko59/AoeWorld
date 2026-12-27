//! The recorded match of every realm, for whoever holds the server's secret
//! (docs/admin.md). An ordinary seat reads its own kingdom at `/match/history`.
use super::{PathBuf, REFERENCE_HZ, archive, io, whole, window::Window};
use crate::{AppState, gameplay_match::authorize};
use aoe_core::{DiplomaticStance, PlayerId};
use aoe_simulation::{BuildingKind, Fight, RealmMinute, UnitKind};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tokio::sync::Semaphore;

const MOST_POINTS: usize = 256;
/// Fights smaller than this are left out unless the asker names another size.
const SMALLEST_BATTLE: u32 = 20;
/// A fight that had a death this shortly ago still runs.
const RUNNING: u64 = 120 * REFERENCE_HZ as u64;
/// A game recorded from its start has its first record by now.
const EARLIEST: u64 = 120 * REFERENCE_HZ as u64;
/// Two readers: the panel asks for one thing after the other.
static READERS: Semaphore = Semaphore::const_new(2);

type Error = (StatusCode, String);

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    fields: Option<String>,
    from: Option<u64>,
    until: Option<u64>,
    points: Option<usize>,
    top: Option<usize>,
    least: Option<u32>,
    step: Option<u64>,
}

/// One reading of the journal.
struct Reading {
    segments: Vec<(PathBuf, u64)>,
    players: Vec<PlayerId>,
    from: u64,
    until: u64,
    points: usize,
    now: u64,
}

async fn answer(
    state: AppState,
    headers: HeaderMap,
    asked: &Asked,
    read: impl FnOnce(&Reading) -> io::Result<Map<String, Value>> + Send + 'static,
) -> Result<Response, Error> {
    authorize(&state, &headers)?;
    let points = asked.points.unwrap_or(120);
    if !(2..=MOST_POINTS).contains(&points) {
        let message = format!("points must be between 2 and {MOST_POINTS}");
        return Err((StatusCode::BAD_REQUEST, message));
    }
    let service = state.gameplay.read().await.clone();
    let now = service.world.read().await.statistics_tick();
    let journal = service.history.journal.as_ref();
    let reading = Reading {
        segments: journal
            .map(|journal| journal.segments())
            .unwrap_or_default(),
        players: service.slots.iter().map(|slot| slot.player).collect(),
        from: asked.from.unwrap_or(0),
        until: asked.until.unwrap_or(now).min(now),
        points,
        now,
    };
    let _turn = READERS
        .acquire()
        .await
        .map_err(|error| (StatusCode::SERVICE_UNAVAILABLE, error.to_string()))?;
    let world = format!("{:016x}", service.world_id());
    let body = tokio::task::spawn_blocking(move || {
        // The saved parts are deleted with the match: hold it while reading.
        let _match = service;
        let mut body = read(&reading)?;
        body.insert("world".into(), json!(world));
        body.insert("hz".into(), json!(REFERENCE_HZ));
        body.insert("now".into(), json!(reading.now));
        io::Result::Ok(body)
    })
    .await
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
    .map_err(|error| {
        tracing::warn!(%error, "the recorded match could not be read");
        (StatusCode::SERVICE_UNAVAILABLE, error.to_string())
    })?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(body)).into_response())
}

fn one(name: &str, value: Value) -> Map<String, Value> {
    Map::from_iter([(name.to_owned(), value)])
}

#[derive(Clone, Copy)]
enum Field {
    Gauge(usize),
    /// Resources brought home, a minute of the game.
    Rate(usize),
    /// Minutes of work of all villagers together.
    VillagerMinutes,
    /// Every kill since the beginning, seen by the victim or not.
    Kills,
}

fn field(name: &str) -> Option<Field> {
    match name {
        "villager_minutes" => return Some(Field::VillagerMinutes),
        "kills" => return Some(Field::Kills),
        _ => {}
    }
    let gauges = [
        ("food", 0),
        ("wood", 1),
        ("gold", 2),
        ("stone", 3),
        ("population", 4),
        ("population_cap", 5),
        ("villagers", 6),
        ("infantry", 7),
        ("ranged", 8),
        ("cavalry", 9),
        ("siege", 10),
        ("support", 11),
        ("army_value", 16),
        ("tiles", 17),
        ("land_ppm", 18),
        ("losses", 20),
    ];
    let rates = ["food_rate", "wood_rate", "gold_rate", "stone_rate"];
    let gauge = gauges.iter().find(|(known, _)| *known == name);
    gauge.map(|(_, at)| Field::Gauge(*at)).or_else(|| {
        let at = rates.iter().position(|known| *known == name)?;
        Some(Field::Rate(at))
    })
}

fn value(window: &Window, field: Field) -> Value {
    match field {
        Field::Gauge(at) => json!(window.gauges[at].last[1]),
        Field::VillagerMinutes => json!(window.villager_ticks / u64::from(60 * REFERENCE_HZ)),
        // Not in a realm's own series: `kills_at` tells them.
        Field::Kills => Value::Null,
        Field::Rate(_) if window.measured_ticks == 0 => Value::Null,
        Field::Rate(at) => {
            let minutes = window.measured_ticks as f64 / f64::from(60 * REFERENCE_HZ);
            json!((window.deliveries[at] as f64 / minutes * 10.0).round() / 10.0)
        }
    }
}

fn realms_through_time(
    reading: &Reading,
    fields: &BTreeMap<String, Field>,
) -> io::Result<Map<String, Value>> {
    let share = (reading.points / reading.segments.len().max(1)).max(1);
    let mut windows = BTreeMap::<PlayerId, BTreeMap<u64, Window>>::new();
    for &player in &reading.players {
        let rows = windows.entry(player).or_default();
        for (root, through) in &reading.segments {
            let until = reading.until.min(*through);
            if reading.from <= until {
                let part = archive::read(root, player, reading.from, until, share)?;
                rows.extend(part.into_iter().map(|window| (window.tick, window)));
            }
        }
    }
    let ticks: BTreeSet<u64> = windows
        .values()
        .flat_map(|rows| rows.keys().copied())
        .collect();
    let ticks: Vec<u64> = ticks.into_iter().collect();
    let kills = if fields.values().any(|field| matches!(field, Field::Kills)) {
        whole::kills_at(&reading.segments, &ticks)?
    } else {
        BTreeMap::new()
    };
    let realms: Map<String, Value> = windows
        .iter()
        .map(|(player, rows)| {
            let series = fields.iter().map(|(name, field)| {
                if matches!(field, Field::Kills) {
                    let none = || vec![0; ticks.len()];
                    let of = kills.get(&player.0).cloned().unwrap_or_else(none);
                    return (name.clone(), json!(of));
                }
                let at = |tick| rows.get(tick).map_or(Value::Null, |row| value(row, *field));
                (name.clone(), ticks.iter().map(at).collect())
            });
            (player.0.to_string(), Value::Object(series.collect()))
        })
        .collect();
    let mut body = one("ticks", json!(ticks));
    body.insert("realms".into(), Value::Object(realms));
    Ok(body)
}

async fn history(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(asked): Query<Asked>,
) -> Result<Response, Error> {
    let bad = |message: String| (StatusCode::BAD_REQUEST, message);
    let names = asked.fields.as_deref().unwrap_or("population");
    let fields = names
        .split(',')
        .map(|name| {
            let known = field(name).ok_or_else(|| bad(format!("unknown field {name}")))?;
            Ok((name.to_owned(), known))
        })
        .collect::<Result<BTreeMap<_, _>, Error>>()?;
    answer(state, headers, &asked, move |reading| {
        realms_through_time(reading, &fields)
    })
    .await
}

fn minute(realm: &RealmMinute) -> Value {
    json!({
        "id": realm.player.0, "age": realm.age, "score": realm.score,
        "value_lost": realm.value_lost, "value_destroyed": realm.value_destroyed,
        "kills": realm.kills, "losses": realm.losses,
        "units": realm.units, "buildings": realm.buildings, "work": realm.work,
        "surrendered_to": realm.surrendered_to.map(|player| player.0),
    })
}

async fn minutes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(asked): Query<Asked>,
) -> Result<Response, Error> {
    let fields = asked.fields.clone();
    answer(state, headers, &asked, move |reading| {
        // Without `fields` a record is told whole.
        let wanted = |name: &str| {
            let list = fields.as_deref();
            name == "id" || list.is_none_or(|list| list.split(',').any(|field| field == name))
        };
        let told = |realm: &RealmMinute| {
            let mut row = minute(realm);
            if let Some(row) = row.as_object_mut() {
                row.retain(|name, _| wanted(name));
            }
            row
        };
        let rows = whole::minutes(
            &reading.segments,
            reading.from,
            reading.until,
            reading.points,
        )?;
        let rows: Vec<Value> = rows
            .iter()
            .map(|(tick, realms)| {
                let realms: Vec<Value> = realms.iter().map(told).collect();
                json!({"tick": tick, "realms": realms})
            })
            .collect();
        let name = |kind: &dyn std::fmt::Debug| format!("{kind:?}");
        let mut body = one("minutes", Value::Array(rows));
        // A kind's number is its place in these lists.
        let units: Vec<String> = UnitKind::CODES.iter().map(|kind| name(kind)).collect();
        let buildings: Vec<String> = BuildingKind::CODES.iter().map(|kind| name(kind)).collect();
        body.insert("unit_kinds".into(), json!(units));
        body.insert("building_kinds".into(), json!(buildings));
        Ok(body)
    })
    .await
}

async fn land(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(asked): Query<Asked>,
) -> Result<Response, Error> {
    answer(state, headers, &asked, |reading| {
        let changes = whole::land(&reading.segments, reading.from, reading.until)?;
        Ok(one("changes", json!(changes)))
    })
    .await
}

async fn encounters(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(asked): Query<Asked>,
) -> Result<Response, Error> {
    let step = asked.step;
    answer(state, headers, &asked, move |reading| {
        let pairs = whole::kills(&reading.segments, reading.from, reading.until, step)?;
        let pairs = pairs.iter().map(|(&(killer, victim), pair)| {
            let mut row = json!([killer, victim, pair.units, pair.aboard]);
            if let (Some(_), Some(row)) = (step, row.as_array_mut()) {
                row.push(
                    pair.steps
                        .iter()
                        .map(|(at, units)| json!([at, units]))
                        .collect(),
                );
            }
            row
        });
        Ok(one("pairs", pairs.collect()))
    })
    .await
}

fn battle(fight: &Fight) -> Value {
    let dead = f64::from(fight.dead.max(1));
    let sides: Vec<Value> = fight
        .sides
        .iter()
        .map(|(player, side)| {
            json!({"id": player.0, "lost": side.lost, "value_lost": side.value_lost,
                   "killed": side.killed, "value_killed": side.value_killed})
        })
        .collect();
    json!({"from": fight.from, "until": fight.until, "dead": fight.dead, "sides": sides,
           "x": fight.places[0] as f64 / dead, "y": fight.places[1] as f64 / dead})
}

async fn battles(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(asked): Query<Asked>,
) -> Result<Response, Error> {
    let top = asked.top.unwrap_or(50);
    let least = asked.least.unwrap_or(SMALLEST_BATTLE);
    answer(state, headers, &asked, move |reading| {
        let mut fights = whole::fights(&reading.segments, reading.from, reading.until)?;
        fights.retain(|fight| fight.dead >= least);
        let worth = |fight: &Fight| {
            fight
                .sides
                .values()
                .map(|side| side.value_lost)
                .sum::<u64>()
        };
        fights.sort_by_cached_key(|fight| (std::cmp::Reverse(worth(fight)), fight.from));
        let runs = |fight: &&Fight| reading.now.saturating_sub(fight.until) <= RUNNING;
        let running: Vec<Value> = fights.iter().filter(runs).map(battle).collect();
        let largest: Vec<Value> = fights.iter().take(top).map(battle).collect();
        let mut body = one("battles", Value::Array(largest));
        body.insert("running".into(), Value::Array(running));
        body.insert("fought".into(), json!(fights.len()));
        Ok(body)
    })
    .await
}

/// Ages reached and realms that gave up, to the minute. What was so at the first
/// record of a game already under way is marked `before`: its moment is unknown.
pub(super) fn told_events(minutes: &[(u64, Vec<RealmMinute>)]) -> Vec<(u64, Value)> {
    let mut last = BTreeMap::<PlayerId, (u8, Option<PlayerId>)>::new();
    let mut events = Vec::new();
    for (tick, realms) in minutes {
        for realm in realms {
            let id = realm.player.0;
            let next = (realm.age, realm.surrendered_to);
            let known = last.insert(realm.player, next);
            let before = known.unwrap_or_default();
            let old = known.is_none() && *tick > EARLIEST;
            if next.0 > before.0 {
                let mut event = json!({"tick": tick, "kind": "age", "id": id, "age": next.0});
                if old {
                    event["before"] = json!(true);
                }
                events.push((*tick, event));
            }
            if let (None, Some(by)) = (before.1, next.1) {
                let mut event = json!({"tick": tick, "kind": "defeat", "id": id, "by": by.0});
                if old {
                    event["before"] = json!(true);
                }
                events.push((*tick, event));
            }
        }
    }
    events
}

async fn events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(asked): Query<Asked>,
) -> Result<Response, Error> {
    answer(state, headers, &asked, |reading| {
        let minutes = whole::minutes(&reading.segments, 0, reading.until, usize::MAX)?;
        let mut events = told_events(&minutes);
        for (tick, a, b, pact, first) in whole::pacts(&reading.segments, reading.until)? {
            let kind = match pact {
                DiplomaticStance::Enemy => "war",
                DiplomaticStance::Neutral => "truce",
                DiplomaticStance::Ally => "alliance",
            };
            let mut event = json!({"tick": tick, "kind": kind, "id": a.0, "with": b.0});
            if first && tick > EARLIEST {
                event["before"] = json!(true);
            }
            events.push((tick, event));
        }
        events.retain(|(tick, _)| *tick >= reading.from);
        events.sort_by_key(|(tick, _)| *tick);
        Ok(one(
            "events",
            events.into_iter().map(|(_, event)| event).collect(),
        ))
    })
    .await
}

async fn machine(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(asked): Query<Asked>,
) -> Result<Response, Error> {
    answer(state, headers, &asked, |reading| {
        let lines = whole::machine(&reading.segments, reading.from, reading.until)?;
        let rows: Vec<Value> = lines
            .iter()
            .map(|(tick, line)| {
                let mut row: Value = serde_json::from_str(line).map_err(io::Error::other)?;
                row["tick"] = json!(tick);
                Ok(row)
            })
            .collect::<io::Result<_>>()?;
        Ok(one("rows", Value::Array(rows)))
    })
    .await
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/history", get(history))
        .route("/admin/minutes", get(minutes))
        .route("/admin/land", get(land))
        .route("/admin/encounters", get(encounters))
        .route("/admin/battles", get(battles))
        .route("/admin/events", get(events))
        .route("/admin/machine", get(machine))
}
