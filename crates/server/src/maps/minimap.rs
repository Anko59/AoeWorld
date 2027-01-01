//! One bounded strategic raster per map package, sampled from the same
//! composed landscape query that produces terrain chunks. It is presentation
//! data for the minimap and whole-map overview, never a gameplay input.
use aoe_core::TileRect;
use aoe_map::{
    EnvironmentPageError, GroundMaterial, MapChunkGenerator, MapPackage, RasterSurface, WaterKind,
};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::Arc,
    time::Duration,
};

/// Largest raster axis. Smaller maps use one sample per tile instead.
pub(crate) const MAX_MINIMAP_SAMPLES_PER_AXIS: u16 = 512;
/// Magic, little-endian axis and two reserved zero bytes.
pub(crate) const MINIMAP_HEADER_BYTES: usize = 8;
pub(crate) const MINIMAP_MAGIC: [u8; 4] = *b"AWMM";
/// Hard response and per-entry cache budget: header plus one byte per sample.
pub(crate) const MAX_MINIMAP_BYTES: usize =
    MINIMAP_HEADER_BYTES + (MAX_MINIMAP_SAMPLES_PER_AXIS as usize).pow(2);
/// Rasters retained across requests; at most `4 * MAX_MINIMAP_BYTES` bytes.
pub(crate) const MAX_CACHED_MINIMAPS: usize = 8;
/// Wall-clock budget for one raster. An exhausted budget fails the request
/// instead of returning a partial raster; nothing partial is cached.
pub(crate) const MINIMAP_TIME_BUDGET: Duration = Duration::from_secs(30);
/// Rasters allowed to finish in the background after their request timed out.
pub(crate) const MAX_BACKGROUND_MINIMAPS: usize = 2;
/// Shade nibble of level ground; 0 is fully shaded and 15 fully lit.
pub(crate) const FLAT_SHADE: u8 = 8;
/// Narrowest river the minimap draws, in 1/256 tiles: 3.5 tiles, the rivers a
/// 4.7 m³/s cutoff kept before small rivers returned at every map size. Narrower
/// streams are real water on the map but would turn the strategic raster
/// into a haze of single pixels, so they are omitted there.
pub(crate) const MINIMAP_MIN_RIVER_WIDTH_UNITS: u16 = 896;
/// Tiles of slack when proving a water sample belongs to no drawn river:
/// the physical channel is warped by up to one and a half tiles and varies by
/// half a tile around the nominal centreline footprint.
const MINIMAP_WARP_MARGIN_TILES: i32 = 3;
/// Summed per-axis rise, in per-mille, that changes the shade by one step.
const SHADE_STEP_PER_MILLE: i64 = 25;

#[path = "minimap_blocks.rs"]
mod blocks;
#[path = "minimap_relief.rs"]
mod relief;
pub(super) use relief::ridge_shade;

/// Low nibble of every raster byte. Values are part of the client contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(crate) enum MinimapClass {
    Grass,
    DryGrass,
    Forest,
    Soil,
    Sand,
    Rock,
    Snow,
    Ice,
    Shore,
    River,
    Lake,
    Ocean,
    Cropland,
    Pasture,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MinimapError {
    EmptyMap,
    OutsideMap,
    Page(EnvironmentPageError),
}

/// Raster axis for a map: one sample per tile up to the fixed maximum.
pub(crate) fn minimap_samples(tiles_per_side: u64) -> u16 {
    tiles_per_side.min(u64::from(MAX_MINIMAP_SAMPLES_PER_AXIS)) as u16
}

/// Tile under the center of raster sample `index` on one axis.
pub(crate) fn minimap_tile(tiles_per_side: u64, samples: u16, index: u16) -> Option<i32> {
    let samples = u64::from(samples);
    if samples == 0 || u64::from(index) >= samples {
        return None;
    }
    let numerator = (u64::from(index) * 2 + 1).checked_mul(tiles_per_side)?;
    i32::try_from((numerator / (samples * 2)).min(tiles_per_side.checked_sub(1)?)).ok()
}

/// Class of one composed landscape point: water first, then canopy, then
/// the composed ground material.
pub(crate) fn classify(surface: impl Into<RasterSurface>) -> MinimapClass {
    let surface = surface.into();
    match surface.water {
        WaterKind::Ocean => return MinimapClass::Ocean,
        WaterKind::Lake => return MinimapClass::Lake,
        WaterKind::River => return MinimapClass::River,
        WaterKind::Shallow => return MinimapClass::Shore,
        WaterKind::None => {}
    }
    match surface.historical_land_use {
        aoe_map::historical_parcels::LandUse::Crop => return MinimapClass::Cropland,
        aoe_map::historical_parcels::LandUse::Grazing => return MinimapClass::Pasture,
        _ => {}
    }
    if surface.canopy_strength > 0 {
        return MinimapClass::Forest;
    }
    match surface.material {
        GroundMaterial::TemperateGrass
        | GroundMaterial::LushGrass
        | GroundMaterial::WornGrass
        | GroundMaterial::JungleGrass
        | GroundMaterial::FlowerGrass => MinimapClass::Grass,
        GroundMaterial::DryGrass | GroundMaterial::GrassDirt | GroundMaterial::Savannah => {
            MinimapClass::DryGrass
        }
        GroundMaterial::ForestFloor | GroundMaterial::Dirt | GroundMaterial::Mud => {
            MinimapClass::Soil
        }
        GroundMaterial::Sand | GroundMaterial::Gravel | GroundMaterial::CrackedDesert => {
            MinimapClass::Sand
        }
        GroundMaterial::Rock => MinimapClass::Rock,
        GroundMaterial::Snow => MinimapClass::Snow,
        GroundMaterial::Ice => MinimapClass::Ice,
        GroundMaterial::Shore
        | GroundMaterial::Water
        | GroundMaterial::DeepWater
        | GroundMaterial::Ford => MinimapClass::Shore,
    }
}

/// Deterministic raster of the composed landscape: `MINIMAP_HEADER_BYTES`
/// then row-major bytes, class in the low nibble and relief shade in the high
/// nibble. Performs exactly `samples²` point queries and allocates at most
/// `MAX_MINIMAP_BYTES` plus at most 24 bytes of scratch per sample, beside the
/// fixed query memos of each worker. A worker also pins its last 32 source
/// pages while it runs: at most 4 × 32 for all fine rasters together and 32
/// for a coarse one, on top of those the page source keeps resident.
#[cfg(test)]
pub(crate) fn minimap_raster(
    generator: &MapChunkGenerator,
    tiles_per_side: u64,
    geographic_millimeters_per_tile: u64,
    elevation_samples_per_axis: u16,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<u8>, MinimapError> {
    minimap_raster_at_samples(
        generator,
        [tiles_per_side; 2],
        geographic_millimeters_per_tile,
        elevation_samples_per_axis,
        minimap_samples(tiles_per_side),
        cancelled,
    )
}

pub(crate) fn minimap_raster_at_samples(
    generator: &MapChunkGenerator,
    sides: [u64; 2],
    geographic_millimeters_per_tile: u64,
    elevation_samples_per_axis: u16,
    samples: u16,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<u8>, MinimapError> {
    let tiles_per_side = sides[0].max(sides[1]);
    let samples = samples.min(minimap_samples(tiles_per_side));
    if samples == 0 {
        return Err(MinimapError::EmptyMap);
    }
    let side = usize::from(samples);
    let points = blocks::Sampler {
        generator,
        sides,
        samples,
        millimeters_per_tile: geographic_millimeters_per_tile,
        cancelled,
    }
    .run()?;
    let heights: Vec<_> = points.iter().map(|point| point.height).collect();
    let spacing_millimeters = (u128::from(tiles_per_side)
        * u128::from(geographic_millimeters_per_tile.max(1))
        / u128::from(samples))
    .clamp(1, i64::MAX as u128) as i64;
    let shades = relief::shades(
        &heights,
        side,
        spacing_millimeters,
        relief::radius(samples, tiles_per_side, elevation_samples_per_axis),
    );
    drop(heights);
    let mut raster =
        Vec::with_capacity((MINIMAP_HEADER_BYTES + side * side).min(MAX_MINIMAP_BYTES));
    raster.extend_from_slice(&MINIMAP_MAGIC);
    raster.extend_from_slice(&samples.to_le_bytes());
    raster.extend_from_slice(&[0, 0]);
    for y in 0..side {
        for x in 0..side {
            let point = &points[y * side + x];
            // Below the last strategic ground layer, the raster alone carries
            // the wall. Keep its sunward edge one sample behind the face.
            let class = if point.cliff {
                MinimapClass::Rock
            } else {
                point.class
            };
            let behind_face = x + 1 < side && y + 1 < side && points[(y + 1) * side + x + 1].cliff;
            let shade = if matches!(
                class,
                MinimapClass::Shore
                    | MinimapClass::River
                    | MinimapClass::Lake
                    | MinimapClass::Ocean
            ) {
                FLAT_SHADE
            } else if behind_face {
                15
            } else if point.cliff {
                0
            } else if point.ridge > 0 {
                point.ridge
            } else {
                shades[y * side + x]
            };
            raster.push(class as u8 | shade << 4);
        }
    }
    Ok(raster)
}

pub(crate) fn package_minimap(
    package: &MapPackage,
    provider: Option<Arc<crate::map_store::PageResidency>>,
    part: Option<TileRect>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<u8>, MinimapError> {
    package_raster(
        package,
        provider,
        part,
        MAX_MINIMAP_SAMPLES_PER_AXIS,
        cancelled,
    )
}

fn package_raster(
    package: &MapPackage,
    provider: Option<Arc<crate::map_store::PageResidency>>,
    part: Option<TileRect>,
    samples: u16,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<u8>, MinimapError> {
    let generator = if package.environment.samples_per_axis == 0 {
        package.generator()
    } else {
        package
            .generator_with_page_provider(
                provider.ok_or(MinimapError::Page(EnvironmentPageError::Missing))?,
            )
            .map_err(|_| MinimapError::Page(EnvironmentPageError::Invalid))?
    };
    let generator = super::chunks::part_of(generator, part).map_err(MinimapError::Page)?;
    let sides = part.map_or([package.estimate.tiles_per_side; 2], |rect| {
        [rect.width() as u64, rect.height() as u64]
    });
    minimap_raster_at_samples(
        &generator,
        sides,
        package.estimate.geographic_millimeters_per_tile,
        package.environment.samples_per_axis,
        samples,
        cancelled,
    )
}

#[path = "minimap_cache.rs"]
mod cache;
#[path = "minimap_http.rs"]
mod http;
pub(crate) use cache::{MinimapCache, Minimaps};
#[cfg(test)]
pub(in crate::maps) use http::finish;
pub(in crate::maps) use http::{coarse_minimap, minimap};
