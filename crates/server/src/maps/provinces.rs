use super::{chunks::browser_keeps, request_cancellation};
use crate::{
    AppState,
    gameplay_match::{MapCoordinates, name_provinces},
    map_store,
};
use aoe_core::{TileCoord, TileRect};
use aoe_map::{MapChunkGenerator, MapPackage, ProvinceView};
use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use std::{path::Path as FsPath, sync::atomic::Ordering};

pub(super) mod resources;

/// Geographic maps label provinces with GeoNames regions; procedural maps, a
/// missing gazetteer or an unparsable view keep the invented names as stored.
/// `origin` is where the view's first tile lies on the map.
fn with_region_names(
    bytes: Vec<u8>,
    package: &MapPackage,
    geodata: &FsPath,
    origin: TileCoord,
) -> Vec<u8> {
    if package.environment.samples_per_axis == 0 {
        return bytes;
    }
    let Ok(mut view) = serde_json::from_slice::<ProvinceView>(&bytes) else {
        return bytes;
    };
    let map = MapCoordinates::new(package.request, package.estimate);
    let shift = |view: &mut ProvinceView, by: TileCoord| {
        for label in &mut view.labels {
            label.at = TileCoord::new(label.at.x + by.x, label.at.y + by.y);
        }
    };
    shift(&mut view, origin);
    if !name_provinces(&mut view, &map, geodata) {
        return bytes;
    }
    shift(&mut view, TileCoord::new(-origin.x, -origin.y));
    serde_json::to_vec(&view).unwrap_or(bytes)
}

/// The provinces of the part of the map that `local` covers, in its own tiles.
fn part_view(
    directory: &FsPath,
    package: &MapPackage,
    part: TileRect,
    local: &MapChunkGenerator,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let side = package.estimate.tiles_per_side as i32;
    let atlas = map_store::provinces::read_atlas(directory, package.content_hash, side)?
        .clip(part, local, cancelled)
        .map_err(|error| error.to_string())?;
    serde_json::to_vec(&atlas.view()).map_err(|error| error.to_string())
}

/// The same local projection for the map endpoint and headless reports.
pub(crate) fn named_view(
    directory: &FsPath,
    package: &MapPackage,
    geodata: &FsPath,
    part: Option<(TileRect, MapChunkGenerator)>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let (bytes, origin) = match part {
        Some((rect, local)) => {
            let bytes = part_view(directory, package, rect, &local, cancelled)?;
            (bytes, rect.min)
        }
        None => (
            map_store::provinces::view(directory, package).map_err(|error| error.to_string())?,
            TileCoord::new(0, 0),
        ),
    };
    Ok(with_region_names(bytes, package, geodata, origin))
}

pub(super) async fn provinces(
    Path(hash): Path<String>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, StatusCode> {
    let package = state
        .map_packages
        .read()
        .await
        .get(&hash)
        .cloned()
        .ok_or(StatusCode::NOT_FOUND)?;
    let directory = state.map_package_directory.ok_or(StatusCode::NOT_FOUND)?;
    let geodata = state.geodata_cache_directory.clone();
    // The strategic projection is public static terrain, like the minimap.
    // Gameplay's blocking-work admission keeps concurrent reads bounded.
    let game = state.gameplay.read().await.clone();
    let part = match game.recorded_part(&package.content_hash) {
        Some(rect) => match game.world.read().await.terrain() {
            aoe_simulation::Terrain::Map { generator, .. } => Some((rect, generator.clone())),
            _ => return Err(StatusCode::NOT_FOUND),
        },
        None => None,
    };
    let kept = browser_keeps(part.as_ref().map(|(rect, _)| *rect));
    let (_cancellation_guard, cancelled) = request_cancellation();
    let bytes = game
        .prepare_terrain(false, move || {
            let cancelled = || cancelled.load(Ordering::Acquire);
            named_view(&directory, &package, &geodata, part, &cancelled)
        })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, kept),
        ],
        bytes,
    ))
}
