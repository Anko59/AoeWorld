//! The far view's resource chart: where the wood, gold, stone, food and fish of
//! a map lie. The client counts them wherever the player has explored, so a
//! forest stands for the same amount whatever the camera shows.
use crate::{
    AppState,
    maps::{chunks::browser_keeps, request_cancellation},
};
use aoe_map::{CHUNK_TILES, NavigationSnapshot, ObjectKind, ResourceKind};
use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use std::sync::atomic::Ordering;

/// Trees are counted per square of this many tiles; other nodes come one by one.
const STAND: i32 = 8;
const PER_AXIS: usize = (CHUNK_TILES / STAND) as usize;
const FISH: u32 = 4;

/// Rows of two little-endian words: `kind | count << 3 | x << 10`, then `y`.
/// `None` when the request was given up.
pub(in crate::maps) fn chart(
    snapshot: &NavigationSnapshot,
    chunks: i32,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut row = |kind: u32, count: u32, x: i32, y: i32| {
        bytes.extend((kind | count << 3 | (x as u32) << 10).to_le_bytes());
        bytes.extend((y as u32).to_le_bytes());
    };
    for (cy, cx) in (0..chunks).flat_map(|cy| (0..chunks).map(move |cx| (cy, cx))) {
        if cancelled() {
            return None;
        }
        let Some(cells) = snapshot.terrain_chunk((cx, cy)) else {
            continue;
        };
        let mut stands = [[0; PER_AXIS]; PER_AXIS];
        for node in cells.flatten().filter_map(|(cell, _)| cell.node) {
            let [x, y] = [node.tile.x, node.tile.y];
            match (node.object, node.kind) {
                (ObjectKind::ShoreFish | ObjectKind::DeepFish, _) => row(FISH, 1, x, y),
                (_, ResourceKind::Wood) => {
                    let [sx, sy] = [x, y].map(|at| (at.rem_euclid(CHUNK_TILES) / STAND) as usize);
                    stands[sy][sx] += 1;
                }
                (_, kind) => row(kind as u32, 1, x, y),
            }
        }
        for (sy, line) in (0..).zip(stands) {
            for (sx, count) in (0..).zip(line).filter(|&(_, count)| count > 0) {
                let [x, y] = [(cx, sx), (cy, sy)]
                    .map(|(chunk, stand)| chunk * CHUNK_TILES + stand * STAND + STAND / 2);
                row(ResourceKind::Wood as u32, count, x, y);
            }
        }
    }
    Some(bytes)
}

/// Public static terrain like the minimap; the client keeps what is unexplored
/// to itself. A map still being prepared answers 503 and is asked for again.
pub(in crate::maps) async fn resources(
    Path(hash): Path<String>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, StatusCode> {
    let package = state.map_packages.read().await.get(&hash).cloned();
    let package = package.ok_or(StatusCode::NOT_FOUND)?;
    let game = state.gameplay.read().await.clone();
    if game.map_hash() != Some(package.content_hash) {
        return Err(StatusCode::NOT_FOUND);
    }
    let kept = browser_keeps(game.recorded_part(&package.content_hash));
    let (target, chunks) = {
        let world = game.world.read().await;
        let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
            return Err(StatusCode::NOT_FOUND);
        };
        let config = world.config();
        let tiles = config.width_tiles.max(config.height_tiles);
        (
            generator.navigation_target(),
            tiles.div_euclid(CHUNK_TILES) + 1,
        )
    };
    let snapshot = target.snapshot().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let (_guard, cancelled) = request_cancellation();
    let bytes = game
        .prepare_terrain(false, move || {
            chart(&snapshot, chunks, &|| cancelled.load(Ordering::Acquire))
        })
        .await
        .map_err(|()| StatusCode::SERVICE_UNAVAILABLE)?
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (header::CACHE_CONTROL, kept),
        ],
        bytes,
    ))
}

#[cfg(test)]
mod tests;
