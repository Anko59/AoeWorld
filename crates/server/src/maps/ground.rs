//! The far view's fine ground: squares of the map with the exact share of
//! trees, water and rock in each sample, counted from the prepared map. The
//! minimap raster has one sample per some twenty tiles of a large map; these
//! squares go from sixteen tiles per sample down to every single tile. The
//! closer ones also say what kind of open land lies between: the patches of
//! grass, dry grass and bare soil that the detailed view draws.
use super::{
    chunks::{browser_keeps, ground_generator, page_residency},
    minimap::{MinimapClass, classify, ridge_shade},
};
use crate::AppState;
use aoe_core::TileCoord;
use aoe_map::{
    CHUNK_TILES, MapChunkGenerator, NavigationSnapshot, NavigationTarget, ResourceKind, WaterKind,
};
use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use std::sync::{Arc, Mutex, PoisonError};

/// Samples a square covers per axis, without its border.
pub(super) const SIDE: usize = 128;
/// One more sample on every edge, so neighbouring squares join smoothly.
pub(super) const STRIDE: usize = SIDE + 2;
/// A sample of level `n` is `2^n` tiles wide.
pub(super) const MAX_LEVEL: u8 = 4;
/// Tree share of a sample beyond the edge of the map.
pub(super) const OUTSIDE: u8 = u8::MAX;
const LAYERS: usize = 3;
/// Open land is told once per two by two samples, with one more on every edge.
pub(super) const LAND_STRIDE: usize = SIDE / 2 + 2;
/// Coarser squares tell none: the minimap raster is about as fine.
pub(super) const LAND_LEVELS: u8 = 2;
/// The high two bits of a water byte give its kind, the others its share.
const WATER_KINDS: [WaterKind; 4] = [
    WaterKind::Shallow,
    WaterKind::Lake,
    WaterKind::River,
    WaterKind::Ocean,
];
const WATER_SHARE: u32 = 63;

type Prepared = ([u8; 32], NavigationTarget);

/// The prepared map of the current game, held weakly beside its hash: one
/// look at the world, then no request waits for a tick.
#[derive(Clone, Debug, Default)]
pub(super) struct GroundSource(Arc<Mutex<Option<Prepared>>>);

impl GroundSource {
    async fn snapshot(&self, state: &AppState, hash: &str) -> Option<Arc<NavigationSnapshot>> {
        let wanted = state.map_packages.read().await.get(hash)?.content_hash;
        let known = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .filter(|(hash, target)| *hash == wanted && target.is_alive());
        if let Some((_, target)) = known {
            return target.snapshot();
        }
        let game = state.gameplay.read().await.clone();
        if game.map_hash() != Some(wanted) {
            return None;
        }
        let target = match game.world.read().await.terrain() {
            aoe_simulation::Terrain::Map { generator, .. } => generator.navigation_target(),
            _ => return None,
        };
        let snapshot = target.snapshot();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((wanted, target));
        snapshot
    }
}

#[derive(Clone, Copy, Default)]
struct Sample {
    tiles: u32,
    trees: u32,
    rock: u32,
    water: [u32; WATER_KINDS.len()],
}

impl Sample {
    fn trees(self) -> u8 {
        if self.tiles == 0 {
            return OUTSIDE;
        }
        share(self.trees, self.tiles, u32::from(OUTSIDE) - 1)
    }

    fn water(self) -> u8 {
        let wet = self.water.iter().sum();
        let kind = (0..WATER_KINDS.len())
            .rev()
            .max_by_key(|&kind| self.water[kind])
            .unwrap_or(0);
        (kind as u8) << 6 | share(wet, self.tiles.max(1), WATER_SHARE)
    }

    fn rock(self) -> u8 {
        share(self.rock, self.tiles.max(1), u32::from(u8::MAX))
    }
}

/// `part` of `whole` on a scale to `full`; a trace never rounds to nothing.
fn share(part: u32, whole: u32, full: u32) -> u8 {
    (part * full).div_ceil(whole).min(full) as u8
}

/// Three layers of `STRIDE²` bytes in row order: trees, water, rock. `None`
/// when no tile of the square lies on the map.
pub(super) fn square(
    snapshot: &NavigationSnapshot,
    level: u8,
    (x, y): (i32, i32),
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<u8>> {
    let size = 1 << level;
    let first = [x, y].map(|at| (at * SIDE as i32 - 1) * size);
    let last = first.map(|at| at + STRIDE as i32 * size - 1);
    let mut samples = vec![Sample::default(); STRIDE * STRIDE];
    let mut seen = false;
    for cy in first[1].div_euclid(CHUNK_TILES)..=last[1].div_euclid(CHUNK_TILES) {
        for cx in first[0].div_euclid(CHUNK_TILES)..=last[0].div_euclid(CHUNK_TILES) {
            if cancelled() {
                return None;
            }
            let Some(cells) = snapshot.terrain_chunk((cx, cy)) else {
                continue;
            };
            for (at, cell) in (0..).zip(cells) {
                let tile = [
                    cx * CHUNK_TILES + at % CHUNK_TILES,
                    cy * CHUNK_TILES + at / CHUNK_TILES,
                ];
                let Some((walk, water)) = cell else { continue };
                if (0..2).any(|axis| tile[axis] < first[axis] || tile[axis] > last[axis]) {
                    continue;
                }
                let [sx, sy] = [0, 1].map(|axis| ((tile[axis] - first[axis]) >> level) as usize);
                let sample = &mut samples[sy * STRIDE + sx];
                seen = true;
                sample.tiles += 1;
                if let Some(kind) = WATER_KINDS.iter().position(|&kind| kind == water) {
                    sample.water[kind] += 1;
                } else if walk
                    .node
                    .is_some_and(|node| node.kind == ResourceKind::Wood)
                {
                    sample.trees += 1;
                } else if !walk.passable {
                    sample.rock += 1;
                }
            }
        }
    }
    let mut bytes = Vec::with_capacity(LAYERS * samples.len());
    for layer in [Sample::trees, Sample::water, Sample::rock] {
        bytes.extend(samples.iter().map(|&sample| layer(sample)));
    }
    seen.then_some(bytes)
}

/// Where the open land shown at a tile is read, up to three tiles away. The
/// parcels of the historical fields are exact squares; this sway, fixed to the
/// world, gives them the uneven edges of the other patches.
pub(super) fn swayed(tile: TileCoord) -> TileCoord {
    const PERIOD: i32 = 7;
    const REACH: i32 = 3;
    let lattice = |x: i32, y: i32, salt: u32| {
        let mut hash = (x as u32).wrapping_mul(0x9e37_79b1)
            ^ (y as u32).wrapping_mul(0x85eb_ca77)
            ^ salt.wrapping_mul(0xc2b2_ae3d);
        hash = (hash ^ (hash >> 15)).wrapping_mul(0x2c1b_3c6d);
        ((hash ^ (hash >> 12)) % 256) as i32
    };
    let (cell_x, cell_y) = (tile.x.div_euclid(PERIOD), tile.y.div_euclid(PERIOD));
    let (fx, fy) = (tile.x.rem_euclid(PERIOD), tile.y.rem_euclid(PERIOD));
    let sway = |salt: u32| {
        let row =
            |y: i32| lattice(cell_x, y, salt) * (PERIOD - fx) + lattice(cell_x + 1, y, salt) * fx;
        let value = (row(cell_y) * (PERIOD - fy) + row(cell_y + 1) * fy) / (PERIOD * PERIOD);
        (value * (2 * REACH + 1) / 256) - REACH
    };
    TileCoord::new(tile.x + sway(1), tile.y + sway(2))
}

/// One byte per two by two samples in row order: the minimap class of the open
/// land at their centre plus one, or zero under water and trees and beyond the
/// map. The classes are those of the raster, so both share one set of colours.
/// The high four bits hold the light on the ridges of a high range, or zero.
pub(super) fn land(
    generator: &MapChunkGenerator,
    level: u8,
    (x, y): (i32, i32),
    millimeters_per_tile: u64,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<u8>> {
    let centre = |square: i32, at: usize| (square * SIDE as i32 + 2 * at as i32 - 1) << level;
    let within = 0..generator.width_tiles();
    let mut bytes = Vec::with_capacity(LAND_STRIDE * LAND_STRIDE);
    for cy in 0..LAND_STRIDE {
        for cx in 0..LAND_STRIDE {
            let tile = TileCoord::new(centre(x, cx), centre(y, cy));
            let shown = if within.contains(&tile.x) && within.contains(&tile.y) {
                swayed(tile)
            } else {
                tile
            };
            let surface = generator
                .raster_surface_with_cancel(shown, cancelled)
                .ok()?;
            let ridge = ridge_shade(generator, tile, 1 << level, millimeters_per_tile, cancelled);
            let kind = match surface.map(classify) {
                None
                | Some(
                    MinimapClass::Forest
                    | MinimapClass::Shore
                    | MinimapClass::River
                    | MinimapClass::Lake
                    | MinimapClass::Ocean,
                ) => 0,
                Some(class) => class as u8 + 1,
            };
            bytes.push(kind | ridge.ok()? << 4);
        }
    }
    Some(bytes)
}

/// Public static terrain like the minimap, whatever the viewer has explored:
/// the client covers what is unknown. A map still being prepared answers 503
/// and the far view keeps its coarser ground meanwhile. The terrain around the
/// player's camera is prepared first.
pub(super) async fn ground(
    Path((hash, level, x, y)): Path<(String, u8, u16, u16)>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, StatusCode> {
    if level > MAX_LEVEL {
        return Err(StatusCode::NOT_FOUND);
    }
    let snapshot = state
        .minimaps
        .ground
        .snapshot(&state, &hash)
        .await
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let game = state.gameplay.read().await.clone();
    let shown = state.map_packages.read().await.get(&hash).cloned();
    let package = shown.ok_or(StatusCode::NOT_FOUND)?;
    let part = game.recorded_part(&package.content_hash);
    let kept = browser_keeps(part);
    let millimeters = package.estimate.geographic_millimeters_per_tile;
    let (_guard, cancelled) = super::request_cancellation();
    let pages = if level <= LAND_LEVELS {
        page_residency(&state, &package, cancelled.clone())
            .await
            .map_err(|(status, _)| status)?
    } else {
        None
    };
    let bytes = game
        .prepare_terrain(false, move || {
            let cancelled = || cancelled.load(std::sync::atomic::Ordering::Acquire);
            let at = (x.into(), y.into());
            let mut bytes =
                square(&snapshot, level, at, &cancelled).ok_or(StatusCode::NOT_FOUND)?;
            if level <= LAND_LEVELS {
                let generator = ground_generator(&package, pages, part)?;
                bytes.extend(
                    land(&generator, level, at, millimeters, &cancelled)
                        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?,
                );
            }
            Ok::<_, StatusCode>(bytes)
        })
        .await
        .map_err(|()| StatusCode::SERVICE_UNAVAILABLE)??;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (header::CACHE_CONTROL, kept),
        ],
        bytes,
    ))
}
