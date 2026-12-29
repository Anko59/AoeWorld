use crate::{AppState, GameplayService, map_jobs, map_store, map_worker, terrain_cache};
use aoe_core::TileCoord;
use aoe_map::{CompactChunk, MAP_GENERATOR_VERSION, MapEstimate, MapPackage, MapRequest};
use aoe_protocol::ResumeToken;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use serde::Serialize;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod chunks;
pub(crate) use chunks::terrain_chunk;
pub(crate) use chunks::{SeatTerrain, page_residency};
mod creation;
pub(super) use creation::{cancel_job, create_job, estimate, job_status, list_jobs};
mod ground;
mod height_bounds;
pub(crate) use height_bounds::height_bounds;
mod minimap;
use minimap::minimap;
pub(crate) use minimap::{
    MINIMAP_HEADER_BYTES, MinimapClass, MinimapError, Minimaps, package_minimap,
};
pub(crate) mod provinces;
mod reset;
mod routes;
pub(super) use reset::reset;
mod startup;
pub(super) use routes::routes;

const CONTROLLER_TOKEN_HEADER: &str = "x-aoeworld-controller-token";
const PREVIEW_SAMPLES_PER_AXIS: u16 = 16;
pub(crate) struct RequestCancellation(Arc<AtomicBool>);

impl Drop for RequestCancellation {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

pub(crate) fn request_cancellation() -> (RequestCancellation, Arc<AtomicBool>) {
    let cancelled = Arc::new(AtomicBool::new(false));
    (RequestCancellation(cancelled.clone()), cancelled)
}

pub(crate) fn controller_token(headers: &HeaderMap) -> Option<ResumeToken> {
    let value = headers.get(CONTROLLER_TOKEN_HEADER)?.to_str().ok()?;
    if value.len() != 48 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0_u8; 24];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(ResumeToken(bytes))
}

async fn require_human_token(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, String)> {
    let token = controller_token(headers).ok_or((
        StatusCode::FORBIDDEN,
        "a human player resume token is required".to_owned(),
    ))?;
    let gameplay = state.gameplay.read().await.clone();
    gameplay.is_human_token(token).then_some(()).ok_or((
        StatusCode::FORBIDDEN,
        "a human player resume token is required".to_owned(),
    ))
}

#[derive(Serialize)]
pub(super) struct GeographicFootprint {
    points: Vec<map_worker::GeographicPoint>,
    distortion: map_worker::ProjectionDistortion,
}

/// Computes the picker boundary through the native WGS84 projection worker;
/// it does not acquire source data or create a map package.
pub(super) async fn footprint(
    State(state): State<AppState>,
    Json(request): Json<MapRequest>,
) -> Result<Json<GeographicFootprint>, (StatusCode, String)> {
    let request = request
        .normalized()
        .map_err(|error| (StatusCode::BAD_REQUEST, error.to_string()))?;
    let worker = state.map_worker.clone().ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "the native geographic projection worker is not configured".to_owned(),
    ))?;
    let footprint =
        tokio::task::spawn_blocking(move || map_worker::geographic_footprint(&worker, request))
            .await
            .map_err(|_| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "geographic projection task failed".to_owned(),
                )
            })?
            .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    Ok(Json(GeographicFootprint {
        points: footprint.points,
        distortion: footprint.distortion,
    }))
}

#[derive(Serialize)]
pub(super) struct Activation {
    content_hash: String,
    tiles_per_side: u64,
    source_lock_count: usize,
    uses_fallback_data: bool,
    start_available: bool,
    message: Option<&'static str>,
}

#[derive(Serialize)]
pub(super) struct PackageSummary {
    content_hash: String,
    request: MapRequest,
    estimate: MapEstimate,
    source_lock_count: usize,
    uses_fallback_data: bool,
}

/// A compact, read-only terrain sample. It deliberately reports tile facts,
/// not a gameplay start decision: activation owns the latter search.
#[derive(Serialize)]
pub(super) struct MapPreview {
    samples_per_axis: u16,
    minimum_height_centimeters: i32,
    maximum_height_centimeters: i32,
    source_backed: bool,
    cells: Vec<PreviewCell>,
}

#[derive(Serialize)]
struct PreviewCell {
    geographic_height_centimeters: i32,
    material: u8,
    biome: u8,
    water: u8,
    passable: bool,
}

pub(crate) async fn prepare_inline_package<T: Send + 'static>(
    state: &AppState,
    prepare: impl FnOnce(&(dyn Fn() -> bool + Sync)) -> Result<T, String> + Send + 'static,
) -> Result<T, (StatusCode, String)> {
    let slot = state
        .inline_map_preparation
        .clone()
        .try_acquire_owned()
        .map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "map package preparation is busy".to_owned(),
            )
        })?;
    let (_cancellation_guard, cancelled) = request_cancellation();
    tokio::task::spawn_blocking(move || {
        // Keep admission until the worker stops, even if its request is dropped.
        let _slot = slot;
        prepare(&|| cancelled.load(Ordering::Acquire))
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "map creation task failed".to_owned(),
        )
    })?
    .map_err(|error| (StatusCode::BAD_REQUEST, error))
}

pub(super) async fn activate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MapRequest>,
) -> Result<Json<Activation>, (StatusCode, String)> {
    require_human_token(&state, &headers).await?;
    let directory = state.map_package_directory.clone();
    let package = prepare_inline_package(&state, move |cancelled| {
        let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new())
            .map_err(|error| error.to_string())?;
        map_store::persist_cancelled(directory.as_deref(), &package, cancelled)
            .map_err(|error| error.to_string())?;
        Ok(package)
    })
    .await?;
    activate_completed(state, package).await
}

#[derive(serde::Deserialize, Default)]
pub(super) struct ActivateOptions {
    /// Forget what earlier matches depleted: start from the generated world.
    fresh: Option<bool>,
}

pub(super) async fn activate_package(
    Path(content_hash): Path<String>,
    State(state): State<AppState>,
    Query(options): Query<ActivateOptions>,
    headers: HeaderMap,
) -> Result<Json<Activation>, (StatusCode, String)> {
    require_human_token(&state, &headers).await?;
    let package = state
        .map_packages
        .read()
        .await
        .get(&content_hash)
        .cloned()
        .ok_or((StatusCode::NOT_FOUND, "unknown map package".to_owned()))?;
    if let (Some(true), Some(directory)) = (options.fresh, state.map_package_directory.clone()) {
        let hash = package.content_hash;
        tokio::task::spawn_blocking(move || {
            GameplayService::forget_saved_resources(&directory, hash)
        })
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "resource reset task failed".to_owned(),
            )
        })?
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    }
    activate_completed(state, package).await
}

async fn activate_completed(
    state: AppState,
    package: MapPackage,
) -> Result<Json<Activation>, (StatusCode, String)> {
    let (_cancellation_guard, cancelled) = request_cancellation();
    let provider = page_residency(&state, &package, cancelled.clone()).await?;
    let activation = Activation {
        content_hash: package.content_hash_hex(),
        tiles_per_side: package.estimate.tiles_per_side,
        source_lock_count: package.source_locks.len(),
        uses_fallback_data: package.source_locks.is_empty(),
        start_available: true,
        message: None,
    };
    let gameplay = tokio::task::spawn_blocking({
        let package = package.clone();
        let directory = state.map_package_directory.clone();
        move || {
            GameplayService::from_stored_map(
                package,
                provider.map(|value| value as Arc<dyn aoe_map::EnvironmentPageProvider>),
                directory,
                &|| cancelled.load(Ordering::Acquire),
            )
            .map_err(|error| error.to_string())
        }
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "map activation task failed".to_owned(),
        )
    })?
    .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    state
        .map_packages
        .write()
        .await
        .insert(activation.content_hash.clone(), package);
    let Some(gameplay) = gameplay else {
        return Ok(Json(Activation {
            start_available: false,
            message: Some("no suitable land start."),
            ..activation
        }));
    };
    let previous = {
        let mut active = state.gameplay.write().await;
        let previous = active.clone();
        *active = gameplay.clone();
        previous
    };
    previous.retire(gameplay.world_id()).await;
    state.generation.fetch_add(1, Ordering::SeqCst);
    Ok(Json(activation))
}

pub(super) async fn list(State(state): State<AppState>) -> Json<Vec<PackageSummary>> {
    Json(
        state
            .map_packages
            .read()
            .await
            .values()
            .map(|package| PackageSummary {
                content_hash: package.content_hash_hex(),
                request: package.request,
                estimate: package.estimate,
                source_lock_count: package.source_locks.len(),
                uses_fallback_data: package.source_locks.is_empty(),
            })
            .collect(),
    )
}

/// Samples immutable map terrain without activation. This lets an all-water
/// or all-ice package remain inspectable even when it has no valid start.
pub(super) async fn preview(
    Path(content_hash): Path<String>,
    State(state): State<AppState>,
) -> Result<Json<MapPreview>, StatusCode> {
    let package = state
        .map_packages
        .read()
        .await
        .get(&content_hash)
        .cloned()
        .ok_or(StatusCode::NOT_FOUND)?;
    let (_cancellation_guard, cancelled) = request_cancellation();
    let provider = page_residency(&state, &package, cancelled.clone())
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    tokio::task::spawn_blocking(move || {
        preview_package(package, provider, &|| cancelled.load(Ordering::Acquire))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map(Json)
    .map_err(|_| StatusCode::NOT_FOUND)
}

fn preview_package(
    package: MapPackage,
    provider: Option<Arc<map_store::PageResidency>>,
    cancelled: &dyn Fn() -> bool,
) -> Result<MapPreview, String> {
    let generator = if package.environment.samples_per_axis == 0 {
        package.generator()
    } else {
        package
            .generator_with_page_provider(
                provider.ok_or_else(|| "prepared package has no page provider".to_owned())?,
            )
            .map_err(|error| error.to_string())?
    };
    let mut cells = Vec::with_capacity(usize::from(PREVIEW_SAMPLES_PER_AXIS).pow(2));
    let mut minimum_height_centimeters = i32::MAX;
    let mut maximum_height_centimeters = i32::MIN;
    for y in 0..PREVIEW_SAMPLES_PER_AXIS {
        for x in 0..PREVIEW_SAMPLES_PER_AXIS {
            let tile = TileCoord::new(
                preview_coordinate(package.estimate.tiles_per_side, x)?,
                preview_coordinate(package.estimate.tiles_per_side, y)?,
            );
            let tile = generator
                .tile_at_with_cancel(tile, cancelled)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "preview sample was outside the package".to_owned())?;
            minimum_height_centimeters =
                minimum_height_centimeters.min(tile.geographic_height_centimeters);
            maximum_height_centimeters =
                maximum_height_centimeters.max(tile.geographic_height_centimeters);
            cells.push(PreviewCell {
                geographic_height_centimeters: tile.geographic_height_centimeters,
                material: tile.material as u8,
                biome: tile.biome as u8,
                water: tile.water as u8,
                passable: tile.passable,
            });
        }
    }
    Ok(MapPreview {
        samples_per_axis: PREVIEW_SAMPLES_PER_AXIS,
        minimum_height_centimeters,
        maximum_height_centimeters,
        source_backed: !package.source_locks.is_empty(),
        cells,
    })
}

fn preview_coordinate(tiles_per_side: u64, sample: u16) -> Result<i32, String> {
    let numerator = u64::from(sample)
        .checked_mul(tiles_per_side)
        .and_then(|value| value.checked_add(tiles_per_side / 2))
        .ok_or_else(|| "preview coordinate overflowed".to_owned())?;
    let coordinate = numerator
        .checked_div(u64::from(PREVIEW_SAMPLES_PER_AXIS))
        .ok_or_else(|| "preview sample count was zero".to_owned())?
        .min(tiles_per_side.saturating_sub(1));
    i32::try_from(coordinate).map_err(|_| "preview coordinate exceeded map bounds".to_owned())
}

pub(super) async fn package(
    Path(content_hash): Path<String>,
    State(state): State<AppState>,
) -> Result<Json<MapPackage>, StatusCode> {
    state
        .map_packages
        .read()
        .await
        .get(&content_hash)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn chunk(
    Path((content_hash, x, y)): Path<(String, i32, i32)>,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CompactChunk>, StatusCode> {
    let cache_key = terrain_cache::Key { content_hash, x, y };
    let gameplay = state.gameplay.read().await.clone();
    let human = match controller_token(&headers) {
        Some(token) => gameplay.is_human_token(token),
        None => false,
    };
    terrain_chunk(&state, cache_key, human).await.map(Json)
}

#[cfg(test)]
mod tests;
