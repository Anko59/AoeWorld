//! HTTP and bounded WebSocket adapter for the synthetic world.
pub mod civilisations;
mod config;
mod gameplay;
mod gameplay_map;
mod gameplay_match;
mod gameplay_sessions;
mod gameplay_transport;
mod map_jobs;
mod map_store;
mod map_worker;
mod maps;
mod page_residency;
#[cfg(any(test, feature = "sampling-profiler"))]
mod sampling;
mod source_qualification;
pub use gameplay::replay;
mod terrain_cache;
pub use config::{AiRuntime, AppStateError, Config, SamplingProfile};
pub use gameplay::{GameplayService, PersistedDepletion, ResourceLifecycleError, SlotInfo};
pub use gameplay_match::admin::client_perf::Cadence as FrameCadence;
pub use gameplay_match::routes::{queue_json, scheduler_json};
pub use gameplay_match::{
    Delivered, HeadlessError, HeadlessMatch, HeadlessPlan, MatchTelemetryRow, ViewerMicros,
};
pub use gameplay_match::{MAX_MATCH_SLOTS, SAVE_VERSION};
pub use gameplay_match::{save_upgrade, saved_start};
pub use map_store::provinces::bake_package_provinces;
pub use map_store::{MAX_PACKAGE_BYTES, MapStoreError, read_package, verify_package};
pub(crate) use map_store::{PageResidency, load as load_map_packages};
#[cfg(feature = "sampling-profiler")]
pub use sampling::spawn as start_sampling_profile;
pub use source_qualification::{
    ScaleQualificationError, SourceCountryProbe, SourceQualificationProgress,
    SourceQualificationReport, SourceScaleEvidence, SourceScalePackageReference,
    run_source_country_probe, run_source_qualification,
    run_source_qualification_with_geographic_reference, run_source_scale_qualification,
};

use aoe_core::{EntityId, Region, Tick};
use aoe_map::MapPackage;
use aoe_protocol::{
    ClientMessage, EntityState, MAX_ENTITIES, ServerMessage, VERSION, decode_client, encode_server,
};
use aoe_scenario::Scenario;
use aoe_simulation::{Entity, World};
use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{Mutex, RwLock, Semaphore},
    time::{MissedTickBehavior, timeout},
};
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};

#[derive(Clone)]
pub struct AppState {
    world: Arc<RwLock<Option<World>>>,
    diagnostic_scenario: Scenario,
    generation: Arc<AtomicU64>,
    tick_deadline_misses: Arc<AtomicU64>,
    build: Arc<str>,
    tick_period: Duration,
    asset_pack: Option<PathBuf>,
    map_package_directory: Option<PathBuf>,
    map_worker: Option<PathBuf>,
    geodata_cache_directory: PathBuf,
    map_packages: Arc<RwLock<BTreeMap<String, MapPackage>>>,
    reuse_prepared_maps: Arc<AtomicBool>,
    page_residencies: Arc<RwLock<page_residency::Registry>>,
    terrain_cache: Arc<Mutex<terrain_cache::TerrainCache>>,
    minimaps: maps::Minimaps,
    map_jobs: Arc<Mutex<map_jobs::Manager>>,
    inline_map_preparation: Arc<Semaphore>,
    gameplay: Arc<RwLock<GameplayService>>,
    /// Secret for `POST /match`; without it match hosting is refused.
    match_admin_token: Option<Arc<str>>,
    tick_stats: Arc<gameplay_match::TickStats>,
    client_perf: Arc<Mutex<gameplay_match::admin::client_perf::Reports>>,
    client_stops: Arc<Mutex<gameplay_transport::client_stop::Reports>>,
    skirmish: Arc<gameplay_match::Skirmish>,
    /// Where AI seats are played (`AOE_AI_RUNTIME`).
    ai_runtime: config::AiRuntime,
}

impl AppState {
    pub fn new(config: &Config, build: impl Into<Arc<str>>) -> Result<Self, AppStateError> {
        if config.map_worker.is_some() {
            map_worker::recover_scratch(&config.geodata_cache_directory)
                .map_err(AppStateError::MapJobs)?;
        }
        let map_packages = map_store::load(config.map_package_directory.as_deref())?;
        let map_jobs =
            map_jobs::Manager::load(config.map_package_directory.as_deref(), &map_packages)
                .map_err(AppStateError::MapJobs)?;
        Ok(Self {
            world: Arc::new(RwLock::new(None)),
            diagnostic_scenario: config.scenario,
            generation: Arc::new(AtomicU64::new(0)),
            tick_deadline_misses: Arc::new(AtomicU64::new(0)),
            build: build.into(),
            tick_period: Duration::from_secs_f64(1.0 / f64::from(config.tick_hz)),
            asset_pack: config.asset_pack.clone(),
            map_package_directory: config.map_package_directory.clone(),
            map_worker: config.map_worker.clone(),
            geodata_cache_directory: config.geodata_cache_directory.clone(),
            map_packages: Arc::new(RwLock::new(map_packages)),
            reuse_prepared_maps: Arc::new(AtomicBool::new(false)),
            page_residencies: Arc::new(RwLock::new(page_residency::Registry::default())),
            terrain_cache: Arc::new(Mutex::new(terrain_cache::TerrainCache::default())),
            minimaps: maps::Minimaps::default(),
            map_jobs: Arc::new(Mutex::new(map_jobs)),
            inline_map_preparation: Arc::new(Semaphore::new(1)),
            gameplay: Arc::new(RwLock::new(GameplayService::new(config.scenario.seed))),
            match_admin_token: Config::match_admin_token_from_env().map(Into::into),
            tick_stats: Arc::default(),
            client_perf: Arc::default(),
            client_stops: Arc::default(),
            skirmish: Arc::new(gameplay_match::Skirmish::from_env(config.bind.port())?),
            ai_runtime: Config::ai_runtime_from_env().unwrap_or_default(),
        })
    }

    pub fn with_gameplay_population(
        config: &Config,
        build: impl Into<Arc<str>>,
    ) -> Result<Self, AppStateError> {
        let mut state = Self::new(config, build)?;
        let gameplay_config = aoe_core::WorldConfig {
            width_tiles: config.scenario.world_size,
            height_tiles: config.scenario.world_size,
            seed: config.scenario.seed,
            ..aoe_core::WorldConfig::default()
        };
        state.gameplay = Arc::new(RwLock::new(GameplayService::with_population(
            gameplay_config,
            config.scenario.entities,
            config.scenario.hotspot_entities,
            config.scenario.players,
            config.scenario.active_extent,
        )?));
        Ok(state)
    }

    /// Enables `POST /match` for callers presenting this secret.
    pub fn with_match_admin_token(mut self, token: impl Into<Arc<str>>) -> Self {
        self.match_admin_token = Some(token.into());
        self
    }

    async fn ensure_diagnostic_world(&self) {
        let mut world = self.world.write().await;
        if world.is_none() {
            *world = Some(World::new(self.diagnostic_scenario));
        }
    }

    pub async fn run_ticks(self) {
        let mut period = self.tick_period;
        let mut interval = tokio::time::interval(period);
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
        // Behind the clock, a tick's delivery overlaps the next tick.
        let mut behind = false;
        loop {
            // Each world is paced at its own rate (`Config::pace_hz`); a new
            // match, resumed save or demo may change it.
            let current = self.gameplay.read().await.clone();
            let hz = Config::pace_hz(current.tick_hz().await);
            let paced = Duration::from_secs_f64(1.0 / f64::from(hz));
            if paced != period {
                period = paced;
                interval = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
                interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
            }
            let scheduled = interval.tick().await;
            let started = tokio::time::Instant::now();
            if let Some(world) = self.world.write().await.as_mut() {
                world.advance();
            }
            let gameplay = self.gameplay.read().await.clone();
            if gameplay.paused() {
                continue;
            }
            gameplay.tick_overlapped(behind).await;
            behind = started.elapsed() >= period;
            self.observe_tick(&gameplay, scheduled, started).await;
        }
    }

    pub fn tick_deadline_misses(&self) -> u64 {
        self.tick_deadline_misses.load(Ordering::Relaxed)
    }
}

#[path = "gameplay/health.rs"]
mod health;
use health::{Health, health};

#[derive(Deserialize)]
struct ReplayQuery {
    scenario: String,
    ticks: u32,
}

#[derive(Serialize)]
struct ReplayResult {
    scenario: String,
    ticks: u32,
    hash: String,
}

async fn replay_hash(Query(query): Query<ReplayQuery>) -> Result<Json<ReplayResult>, StatusCode> {
    if query.ticks > 64 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let scenario = aoe_scenario::named(&query.scenario).ok_or(StatusCode::BAD_REQUEST)?;
    let ticks = query.ticks;
    tokio::task::spawn_blocking(move || {
        let mut world = World::new(scenario);
        for _ in 0..ticks {
            world.advance();
        }
        Json(ReplayResult {
            scenario: scenario.name.to_owned(),
            ticks,
            hash: world.canonical_hash_hex(),
        })
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn select_scenario(
    Path(name): Path<String>,
    State(state): State<AppState>,
) -> Result<Json<Health>, StatusCode> {
    let scenario = aoe_scenario::named(&name).ok_or(StatusCode::BAD_REQUEST)?;
    let next = tokio::task::spawn_blocking(move || World::new(scenario))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    *state.world.write().await = Some(next);
    state.generation.fetch_add(1, Ordering::SeqCst);
    Ok(health(State(state)).await)
}

async fn websocket(State(state): State<AppState>, upgrade: WebSocketUpgrade) -> impl IntoResponse {
    state.ensure_diagnostic_world().await;
    upgrade
        .max_message_size(aoe_protocol::MAX_MESSAGE)
        .on_upgrade(move |socket| client(socket, state))
}

async fn gameplay_websocket(
    State(state): State<AppState>,
    upgrade: WebSocketUpgrade,
) -> impl IntoResponse {
    let gameplay = state.gameplay.read().await.clone();
    upgrade
        .max_message_size(aoe_protocol::GAMEPLAY_MAX_MESSAGE)
        .on_upgrade(move |socket| gameplay_transport::handle_socket(gameplay, socket))
}

/// Ignored web copies of the generated paintings, relative to the server's root.
const SERIES_ART_DIR: &str = "local-assets/series-art";

pub fn app(state: AppState) -> Router {
    let asset_pack = state.asset_pack.clone();
    let router = Router::new()
        .route("/health", get(health))
        .route("/replay-hash", get(replay_hash))
        .merge(maps::routes())
        .route("/scenario/{name}", post(select_scenario))
        .route("/ws", get(websocket))
        .route("/game/ws", get(gameplay_websocket))
        .merge(gameplay_match::routes())
        .merge(gameplay_transport::client_stop::routes())
        .merge(gameplay::arena::routes())
        .fallback_service(ServeDir::new("web").append_index_html_on_directories(true))
        .with_state(state);
    let router = if let Some(pack) = asset_pack {
        router.nest_service("/asset-pack", ServeDir::new(pack))
    } else {
        router
    };
    // Optional local paintings (`make assets-series-art`) for the menu and
    // loading art. Absent directory: the page falls back to bundled art.
    let router = if std::path::Path::new(SERIES_ART_DIR).is_dir() {
        router.nest_service("/series-art", ServeDir::new(SERIES_ART_DIR))
    } else {
        router
    };
    // Builds replace the client and pack files in place under fixed URLs.
    // Revalidate them so a cached manifest cannot outlive its build.
    router.layer(SetResponseHeaderLayer::overriding(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-cache"),
    ))
}

/// The listener the server serves [`app`] from: every connection it accepts
/// has TCP_NODELAY set. A tick's frames are small, and with Nagle's algorithm
/// the kernel holds one back until the peer acknowledges the write before it,
/// which can take most of a tick.
pub fn nodelay(
    listener: tokio::net::TcpListener,
) -> impl axum::serve::Listener<Io = tokio::net::TcpStream, Addr = std::net::SocketAddr> {
    use axum::serve::ListenerExt;
    listener.tap_io(|stream| {
        // A connection that refuses the option is served all the same.
        let _ = stream.set_nodelay(true);
    })
}

fn states(entities: Vec<Entity>) -> BTreeMap<EntityId, EntityState> {
    entities
        .into_iter()
        .map(|e| {
            (
                e.id,
                EntityState {
                    id: e.id,
                    player: e.player,
                    position: e.position,
                },
            )
        })
        .collect()
}

async fn send(socket: &mut WebSocket, message: ServerMessage) -> bool {
    let Ok(bytes) = encode_server(&message) else {
        return false;
    };
    timeout(
        Duration::from_millis(500),
        socket.send(Message::Binary(bytes.into())),
    )
    .await
    .is_ok_and(|result| result.is_ok())
}

async fn error(socket: &mut WebSocket, code: u16, message: &str) {
    let _ = send(
        socket,
        ServerMessage::Error {
            code,
            message: message.to_owned(),
        },
    )
    .await;
}

async fn snapshot(
    socket: &mut WebSocket,
    state: &AppState,
    region: Region,
) -> Option<(Tick, BTreeMap<EntityId, EntityState>)> {
    let world_guard = state.world.read().await;
    let world = world_guard.as_ref()?;
    let tick = world.tick();
    let entities = states(world.query(region));
    if entities.len() > MAX_ENTITIES {
        drop(world_guard);
        error(
            socket,
            413,
            "subscribed region exceeds protocol entity limit",
        )
        .await;
        return None;
    }
    let response = ServerMessage::Snapshot {
        tick,
        region,
        entities: entities.values().copied().collect(),
        loaded_chunks: world.loaded_chunks() as u32,
        total_entities: world.entities().len() as u32,
    };
    drop(world_guard);
    send(socket, response).await.then_some((tick, entities))
}

async fn client(mut socket: WebSocket, state: AppState) {
    let hello = timeout(Duration::from_secs(5), socket.next()).await;
    let Ok(Some(Ok(Message::Binary(bytes)))) = hello else {
        return;
    };
    match decode_client(&bytes) {
        Ok(ClientMessage::Hello { version: VERSION }) => {}
        Ok(ClientMessage::Hello { .. }) => {
            error(&mut socket, 426, "protocol version mismatch").await;
            return;
        }
        _ => {
            error(&mut socket, 400, "expected binary hello").await;
            return;
        }
    }
    let scenario = state
        .world
        .read()
        .await
        .as_ref()
        .map(World::scenario)
        .unwrap_or(state.diagnostic_scenario);
    if !send(
        &mut socket,
        ServerMessage::Hello {
            version: VERSION,
            build: state.build.to_string(),
            scenario: scenario.name.to_owned(),
            world_size: scenario.world_size,
        },
    )
    .await
    {
        return;
    }

    let mut observed_generation = state.generation.load(Ordering::SeqCst);

    let mut region: Option<Region> = None;
    let mut previous = BTreeMap::new();
    let mut last_tick = Tick(0);
    let mut interval = tokio::time::interval(state.tick_period);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            incoming = socket.next() => {
                let Some(Ok(Message::Binary(bytes))) = incoming else { break; };
                match decode_client(&bytes) {
                    Ok(ClientMessage::Subscribe { region: requested }) if requested.valid(state.world.read().await.as_ref().map_or(state.diagnostic_scenario.world_size, |world| world.scenario().world_size)) => {
                        region = Some(requested);
                        if let Some((tick, entities)) = snapshot(&mut socket, &state, requested).await { last_tick = tick; previous = entities; } else { break; }
                    }
                    Ok(ClientMessage::Resync) => {
                        if let Some(requested) = region {
                            if let Some((tick, entities)) = snapshot(&mut socket, &state, requested).await { last_tick = tick; previous = entities; } else { break; }
                        } else { error(&mut socket, 400, "subscribe before resync").await; }
                    }
                    _ => { error(&mut socket, 400, "invalid request or region").await; break; }
                }
            }
            _ = interval.tick(), if region.is_some() => {
                let generation = state.generation.load(Ordering::SeqCst);
                if generation != observed_generation {
                    observed_generation = generation;
                    region = None;
                    previous.clear();
                    let scenario = state
                        .world
                        .read()
                        .await
                        .as_ref()
                        .map(World::scenario)
                        .unwrap_or(state.diagnostic_scenario);
                    if !send(&mut socket, ServerMessage::Hello { version: VERSION, build: state.build.to_string(), scenario: scenario.name.to_owned(), world_size: scenario.world_size }).await { break; }
                    continue;
                }
                let Some(requested) = region else { continue; };
                let world_guard = state.world.read().await;
                let Some(world) = world_guard.as_ref() else { continue; };
                if world.tick() == last_tick { continue; }
                let tick = world.tick();
                let next = states(world.query(requested));
                drop(world_guard);
                if next.len() > MAX_ENTITIES {
                    error(&mut socket, 413, "subscribed region exceeds protocol entity limit").await;
                    break;
                }
                let upserts = next.iter().filter_map(|(id, value)| (previous.get(id) != Some(value)).then_some(*value)).collect();
                let removals = previous.keys().filter(|id| !next.contains_key(id)).copied().collect();
                if !send(&mut socket, ServerMessage::Delta { tick, upserts, removals }).await { break; }
                previous = next;
                last_tick = tick;
            }
        }
    }
}

#[cfg(test)]
mod tests;
