use crate::{AppState, map_store};
use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
};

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
    // The strategic projection is public static terrain, like the minimap.
    // Gameplay's blocking-work admission keeps concurrent reads bounded.
    let game = state.gameplay.read().await.clone();
    let bytes = game
        .prepare_terrain(false, move || {
            map_store::provinces::view(&directory, &package)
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
