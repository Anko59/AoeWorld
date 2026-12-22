//! Saved games: the person saves a running match from the game menu and
//! resumes it later from the main menu. A save is a file under `saves/` inside
//! the map package directory (the dev server's one writable, Git-ignored mount): the match's seats and a
//! `WorldSnapshot`, with a small JSON card next to it for listing. Resuming
//! builds the same map, restores the snapshot into it, and starts the AI
//! opponents again with the ordinary skirmish machinery.
use super::{MatchError, MatchPaths, MatchRules, skirmish, warmup};
use crate::{AppState, GameplayService};
use aoe_core::PlayerId;
use aoe_map::{EnvironmentPageProvider, MapPackage};
use aoe_simulation::{GameWorld, GameWorldError, WorldSnapshot};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path as FsPath, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;

mod storage;
mod timing;

mod format;
pub use format::SAVE_VERSION;
use format::SaveVersion;
pub use format::{SaveCard, SaveFile, SaveSeat};
const MAX_NAME: usize = 60;
pub const MAX_SAVE_BYTES: u64 = 2 << 30;

type Error = (StatusCode, String);

pub(crate) fn directory(state: &AppState) -> Option<PathBuf> {
    Some(state.map_package_directory.as_deref()?.join("saves"))
}

fn slug(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    slug.trim_matches('-').chars().take(24).collect()
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl GameplayService {
    /// Restore through the ordinary save loader, including navigation and warmup,
    /// without starting any AI processes, sockets or tick clock.
    /// Restores `save` stepping at `hz`: a recording's own rate, since its
    /// ticks count in it (`Recording::tick_hz`).
    pub fn from_saved_replay(
        save: &FsPath,
        packages: &FsPath,
        hz: u32,
    ) -> Result<(Self, aoe_simulation::RestoreReport), String> {
        let id = save
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("invalid save path")?;
        let loaded =
            read_save(save.parent().ok_or("save has no parent")?, id).map_err(|(_, e)| e)?;
        let bytes = std::fs::read(packages.join(format!("{}.json", loaded.card.map_hash)))
            .map_err(|e| e.to_string())?;
        let package: MapPackage = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        package.validate().map_err(|e| e.to_string())?;
        if package.content_hash_hex() != loaded.card.map_hash {
            return Err("save map identity mismatch".to_owned());
        }
        let provider = if package.environment.samples_per_axis == 0 {
            None
        } else {
            Some(
                crate::map_store::PageResidency::open(packages, &package, &|| false)
                    .map_err(|e| e.to_string())?
                    as Arc<dyn EnvironmentPageProvider>,
            )
        };
        // A replay is measured: bake the package's static navigation and
        // water now, so no tick runs on lazy terrain beside a background bake.
        crate::map_store::navigation::prepare_package(
            &package,
            Some(packages),
            &|| false,
            &|_, _| {},
        )?;
        resume_service(package, provider, loaded, &|| false, Some(packages), hz)
            .map_err(|e| e.to_string())
    }
    /// Writes this match to `directory` as `name`.
    pub(crate) async fn save_game(
        &self,
        directory: PathBuf,
        name: String,
    ) -> Result<SaveCard, String> {
        let hash = self.map_hash().ok_or("this game has no map to save")?;
        let seats: Vec<SaveSeat> = self
            .slots
            .iter()
            .map(|slot| SaveSeat {
                primary_unit_id: slot.primary_unit_id.0,
                human: slot.human,
                name: slot.name.clone(),
            })
            .collect();
        let guard = self.world.clone().read_owned().await;
        let started = std::time::Instant::now();
        let checkpoint = self.history.checkpoint(&guard);
        // The match waits for as long as the guard is held.
        let world = tokio::task::spawn_blocking(move || {
            guard
                .capture(hash)
                .ok_or("this game's terrain cannot be saved")
        })
        .await
        .map_err(|_| "the snapshot task failed")??;
        let ms = started.elapsed().as_millis() as u64;
        tracing::info!(ms, "the match waited while its save was read");
        let save_directory = directory.clone();
        let (disk, name) = tokio::task::spawn_blocking(move || {
            storage::Prepared::new(&save_directory, &name).map(|disk| (disk, name))
        })
        .await
        .map_err(|_| "the save preparation task failed")?
        .map_err(|error| error.to_string())?;
        let history = self
            .history
            .seal(checkpoint, disk.archive.clone())
            .await
            .map_err(|error| error.to_string())?;
        tokio::task::spawn_blocking(move || {
            let world = world.finish();
            let tick = world.tick;
            let (units, buildings) = (world.units.len(), world.buildings.len());
            let opponents = seats.iter().filter(|seat| !seat.human).count();
            let bytes = postcard::to_allocvec(&SaveFile {
                version: SAVE_VERSION,
                seats,
                world,
                history,
            })
            .map_err(|error| error.to_string())?;
            let card = SaveCard {
                id: disk.id.clone(),
                name,
                saved_at: disk.saved_at,
                // A snapshot counts reference ticks, whatever the world's rate.
                tick,
                game_seconds: tick / u64::from(aoe_core::REFERENCE_HZ),
                map_hash: hash.iter().map(|byte| format!("{byte:02x}")).collect(),
                opponents,
                units,
                buildings,
                bytes: bytes.len() as u64,
                save_ms: started.elapsed().as_millis() as u64,
            };
            disk.publish(&directory, &bytes, &card)
                .map_err(|error| error.to_string())?;
            Ok(card)
        })
        .await
        .map_err(|_| "the save task failed".to_owned())?
    }
}

fn list(directory: &FsPath) -> Vec<SaveCard> {
    let mut cards: Vec<SaveCard> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "json"))
        .filter_map(|entry| serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok())
        .filter(|card: &SaveCard| directory.join(format!("{}.save", card.id)).exists())
        .collect();
    cards.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then(a.id.cmp(&b.id)));
    cards
}

/// A save read back: what `Resume` needs before it builds the world.
pub(super) struct Loaded {
    file: SaveFile,
    pub(super) card: SaveCard,
    history_archive: Option<Arc<TempDir>>,
}

pub(super) fn load_file(state: &AppState, id: &str) -> Result<Loaded, Error> {
    let missing = || (StatusCode::NOT_FOUND, "unknown saved game".to_owned());
    read_save(&directory(state).ok_or_else(missing)?, id)
}

fn read_save(directory: &FsPath, id: &str) -> Result<Loaded, Error> {
    let missing = || (StatusCode::NOT_FOUND, "unknown saved game".to_owned());
    if !valid_id(id) {
        return Err(missing());
    }
    let card: SaveCard = serde_json::from_slice(
        &std::fs::read(directory.join(format!("{id}.json"))).map_err(|_| missing())?,
    )
    .map_err(|_| missing())?;
    let path = directory.join(format!("{id}.save"));
    let length = std::fs::metadata(&path).map_err(|_| missing())?.len();
    if length > MAX_SAVE_BYTES {
        return Err((
            StatusCode::BAD_REQUEST,
            "the saved game is too large".to_owned(),
        ));
    }
    let bytes = std::fs::read(&path).map_err(|_| missing())?;
    // The version gate runs before the body, so a save this build cannot parse
    // is reported as another version rather than as a decoding failure.
    let (header, _) = postcard::take_from_bytes::<SaveVersion>(&bytes).map_err(|error| {
        (
            StatusCode::BAD_REQUEST,
            format!("the saved game is unreadable: {error}"),
        )
    })?;
    if header.version != SAVE_VERSION {
        return Err((
            StatusCode::BAD_REQUEST,
            "the saved game is from another version".to_owned(),
        ));
    }
    let file: SaveFile = postcard::from_bytes(&bytes).map_err(|error| {
        (
            StatusCode::BAD_REQUEST,
            format!("the saved game is unreadable: {error}"),
        )
    })?;
    let history_archive = file.history.as_ref().and_then(|history| {
        storage::pin(directory, id, history)
            .inspect_err(|error| tracing::warn!(%error, "saved match history unavailable"))
            .ok()
            .flatten()
    });
    Ok(Loaded {
        file,
        card,
        history_archive,
    })
}

/// A request to resume a save takes its map and opponent count from the save.
pub(super) fn resolve(
    state: &AppState,
    save: &mut Option<String>,
    map_hash: &mut String,
    opponents: &mut usize,
) -> Result<Option<Box<Loaded>>, Error> {
    let Some(id) = save.as_deref() else {
        return Ok(None);
    };
    let loaded = load_file(state, id)?;
    map_hash.clone_from(&loaded.card.map_hash);
    *opponents = loaded.opponents();
    Ok(Some(Box::new(loaded)))
}

/// Makes the match of a skirmish: the saved one when `resume` is given, with
/// the microseconds of its restore, whole and by phase; else a new one with
/// villages placed from `seed`.
pub(super) async fn build(
    package: MapPackage,
    provider: Option<Arc<dyn aoe_map::EnvironmentPageProvider>>,
    resume: Option<Box<Loaded>>,
    humans: Vec<bool>,
    (rules, placed): (MatchRules, Arc<std::sync::atomic::AtomicUsize>),
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    paths: MatchPaths,
) -> Result<(GameplayService, timing::Spent), String> {
    use std::sync::atomic::Ordering;
    let recording = if resume.is_some() {
        crate::Config::command_recording_from_env()?
    } else {
        None
    };
    let (service, spent) = tokio::task::spawn_blocking(move || {
        let cancelled = || cancelled.load(Ordering::Acquire);
        match resume {
            Some(loaded) => {
                let hz = crate::Config::sim_hz_from_env();
                resume_with(
                    package,
                    provider,
                    *loaded,
                    &cancelled,
                    paths.packages.as_deref(),
                    hz,
                    timing::restore,
                )
                .map(|(service, (report, spent))| {
                    tracing::info!(?report, "saved game restored");
                    (service, spent)
                })
            }
            None => GameplayService::from_match_rules_stored(
                package, provider, &humans, &rules, &placed, &cancelled, &paths,
            )
            .map(|built| (built.0, (None, None))),
        }
    })
    .await
    .map_err(|_| "match task failed".to_owned())?
    .map_err(|error| error.to_string())?;
    if let Some((path, ticks)) = recording {
        service
            .start_saved_recording(&path, ticks)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok((service, spent))
}

impl Loaded {
    pub(super) fn opponents(&self) -> usize {
        self.card.opponents
    }
}

/// The saved match as a running service: the same map, the snapshot restored
/// into it, one seat per saved seat (fresh tokens).
fn resume_service(
    package: MapPackage,
    provider: Option<Arc<dyn EnvironmentPageProvider>>,
    loaded: Loaded,
    cancelled: &dyn Fn() -> bool,
    directory: Option<&FsPath>,
    tick_hz: u32,
) -> Result<(GameplayService, aoe_simulation::RestoreReport), MatchError> {
    resume_with(
        package,
        provider,
        loaded,
        cancelled,
        directory,
        tick_hz,
        |world, saved, hash, cancelled| {
            let saved = std::borrow::Cow::Owned(saved);
            world.restore_snapshot_with_probe(saved, hash, cancelled, &mut |_| {})
        },
    )
}

/// `resume_service`, with the snapshot put back by `restore`.
fn resume_with<R>(
    package: MapPackage,
    provider: Option<Arc<dyn EnvironmentPageProvider>>,
    loaded: Loaded,
    cancelled: &dyn Fn() -> bool,
    directory: Option<&FsPath>,
    tick_hz: u32,
    restore: timing::Restore<R>,
) -> Result<(GameplayService, R), MatchError> {
    let content_hash = package.content_hash;
    let content_hash_hex = package.content_hash_hex();
    let metadata = crate::gameplay_map::map_metadata(&package);
    let mut world = match provider {
        Some(provider) => GameWorld::from_page_provider(package, provider)?,
        None if package.environment.samples_per_axis == 0 => GameWorld::from_map(package)?,
        None => return Err(GameWorldError::InvalidTerrain.into()),
    };
    crate::map_store::provinces::install(&mut world, content_hash, directory)
        .map_err(MatchError::Navigation)?;
    crate::map_store::navigation::prepare_world(&world, content_hash, directory, cancelled)
        .map_err(MatchError::Navigation)?;
    world
        .prepare_navigation(cancelled)
        .map_err(GameWorldError::Environment)?;
    let seats = &loaded.file.seats;
    world.set_limits(MatchRules::default().limits(seats.len()));
    // A save holds reference ticks; it resumes at `tick_hz`.
    world.set_tick_hz(tick_hz);
    // Reconstitute unseen AI work trips when we reissue saved jobs.
    let humans: Vec<_> = seats
        .iter()
        .enumerate()
        .filter_map(|(i, seat)| seat.human.then_some(PlayerId(i as u16)))
        .collect();
    world.set_human_seats(&humans);
    let saved = loaded.file.world;
    let report = restore(&mut world, saved, content_hash, cancelled).map_err(|error| {
        MatchError::Navigation(format!("the saved game cannot be restored: {error}"))
    })?;
    let starts: Vec<aoe_core::EntityId> = seats
        .iter()
        .map(|seat| aoe_core::EntityId(seat.primary_unit_id))
        .collect();
    let humans: Vec<bool> = seats.iter().map(|seat| seat.human).collect();
    let terrain = warmup::camera(&world, &starts, &humans, &content_hash_hex, cancelled)?;
    warmup::prepare(&world, &starts, cancelled)?;
    world
        .prepare_navigation(cancelled)
        .map_err(GameWorldError::Environment)?;
    let setups = starts
        .into_iter()
        .zip(humans)
        .enumerate()
        .map(
            |(index, (primary_unit_id, human))| crate::gameplay::SlotSetup {
                player: PlayerId(index as u16),
                primary_unit_id,
                human,
            },
        )
        .collect::<Vec<_>>();
    let names = setups
        .iter()
        .zip(seats)
        .filter_map(|(setup, seat)| Some((setup.player, seat.name.clone()?)))
        .collect();
    let service = GameplayService::from_named_world_slots_with_history(
        world,
        setups,
        Some(content_hash),
        Some(metadata),
        names,
        loaded
            .file
            .history
            .map(|history| (history, loaded.history_archive)),
    );
    service.install_initial_terrain(terrain);
    Ok((service, report))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveRequest {
    name: String,
}

async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SaveRequest>,
) -> Result<Json<SaveCard>, Error> {
    skirmish::authorize(&state, &headers).await?;
    let name = request
        .name
        .trim()
        .chars()
        .take(MAX_NAME)
        .collect::<String>();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name the saved game".to_owned()));
    }
    let directory = directory(&state).ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "this server has no save directory".to_owned(),
    ))?;
    let service = state.gameplay.read().await.clone();
    let card = service
        .save_game(directory, name)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    tracing::info!(id = %card.id, bytes = card.bytes, ms = card.save_ms, "game saved");
    Ok(Json(card))
}

async fn index(State(state): State<AppState>) -> Json<Vec<SaveCard>> {
    Json(directory(&state).map(|d| list(&d)).unwrap_or_default())
}

async fn remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, Error> {
    skirmish::authorize(&state, &headers).await?;
    if !valid_id(&id) {
        return Err((StatusCode::NOT_FOUND, "unknown saved game".to_owned()));
    }
    let directory =
        directory(&state).ok_or((StatusCode::NOT_FOUND, "unknown saved game".to_owned()))?;
    tokio::task::spawn_blocking(move || storage::remove(&directory, &id))
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn routes() -> axum::Router<AppState> {
    use axum::routing::{delete, get};
    axum::Router::new()
        .route("/saves", get(index).post(create))
        .route("/saves/{id}", delete(remove))
}

#[cfg(test)]
mod tests;
