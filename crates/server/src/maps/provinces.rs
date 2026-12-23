use crate::{
    AppState,
    gameplay_match::{MapCoordinates, name_provinces},
    map_store,
};
use aoe_map::{MapPackage, ProvinceView};
use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use std::path::Path as FsPath;

pub(super) mod resources;

/// Geographic maps label provinces with GeoNames regions; procedural maps, a
/// missing gazetteer or an unparsable view keep the invented names as stored.
fn with_region_names(bytes: Vec<u8>, package: &MapPackage, geodata: &FsPath) -> Vec<u8> {
    if package.environment.samples_per_axis == 0 {
        return bytes;
    }
    let Ok(mut view) = serde_json::from_slice::<ProvinceView>(&bytes) else {
        return bytes;
    };
    let map = MapCoordinates::new(package.request, package.estimate);
    if !name_provinces(&mut view, &map, geodata) {
        return bytes;
    }
    serde_json::to_vec(&view).unwrap_or(bytes)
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
    let bytes = game
        .prepare_terrain(false, move || {
            let bytes = map_store::provinces::view(&directory, &package)?;
            Ok::<_, map_store::MapStoreError>(with_region_names(bytes, &package, &geodata))
        })
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "public, max-age=86400, immutable"),
        ],
        bytes,
    ))
}
