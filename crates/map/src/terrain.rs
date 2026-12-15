use crate::biome::{PreparedBiome, level_zero_biome_pages};
use crate::biome_rules::Biome;
use crate::land_use::{HistoricalLandUse, level_zero_land_use_pages};
use crate::water::{PreparedWater, level_zero_water_pages};
use crate::{
    ELEVATION_LEVEL_CENTIMETERS, ElevationPage, EnvironmentError, EnvironmentPageError,
    EnvironmentPageProvider, HistoricalLandUsePage, HydrologyObservation, PotentialBiomePage,
    PreparedEnvironment, Ratio, WaterPage,
};
use aoe_core::TileCoord;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub(crate) const GOLD_PILE_AMOUNT: u16 = 3_200;

mod elevation;
mod fallback;
mod geometry;
mod landscape_dispatch;
mod point_memo;
mod walk_cache;
pub use landscape_dispatch::{LandscapePoint, RasterSurface};
pub use walk_cache::{
    NavigationPhase, NavigationProbe, NavigationSpan, NavigationTarget, WALK_CACHE_MAX_BYTES,
    WalkCell,
};
pub(crate) mod landscape;
#[path = "terrain/landscape/queries.rs"]
mod landscape_queries;
pub use landscape_queries::{LandscapePolicy, LandscapeSample};
#[path = "terrain/landscape/data.rs"]
mod landscape_data;
pub use landscape_data::{
    DecorationFamily, EcologicalPalette, LandscapeAppearance, LandscapeChunk, LandscapeDecoration,
    LandscapeResource, LandscapeTile, NativeExposure, NativeHeightBand, ResourceVisualFamily,
};
mod provider;
mod relief;
mod resources;
mod shoreline;
mod surface;
mod vegetation;
use elevation::PreparedElevation;
pub use surface::{EdgePassability, SurfaceDiagonal, SurfaceKind, TileSurface};

fn validate_vector_environment(environment: &PreparedEnvironment) -> Result<(), EnvironmentError> {
    if environment.hydrology_evidence.is_some() {
        return Err(EnvironmentError::InvalidIndex);
    }
    environment.validate()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum GroundMaterial {
    TemperateGrass,
    DryGrass,
    LushGrass,
    ForestFloor,
    Dirt,
    Sand,
    Rock,
    Mud,
    Snow,
    Ice,
    /// Shallow water art: the rim of open water, river margins and wetlands.
    Shore,
    /// Medium-depth water.
    Water,
    /// Open water with no land within the medium reach.
    DeepWater,
    /// Walkable river crossings generated where local slopes permit them.
    Ford,
    /// Grass broken by bare soil; drawn variety only, like the two below.
    GrassDirt,
    WornGrass,
    Gravel,
    /// DE savannah (terrain 41): dry open grass of savanna and steppe.
    Savannah,
    /// DE cracked desert (terrain 45): baked desert ground between dunes.
    CrackedDesert,
    /// DE jungle grass (terrain 60): dense tropical turf.
    JungleGrass,
    /// DE flower grass (terrain 122): meadow patches of temperate and wooded land.
    FlowerGrass,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum WaterKind {
    None,
    Shallow,
    Lake,
    River,
    Ocean,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Provenance {
    SourceDerived,
    ModelDerived,
    Procedural,
    Fallback,
    HistoricallyCorrected,
}

pub use aoe_core::ResourceKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ObjectKind {
    Tree,
    ForageBush,
    GoldDeposit,
    StoneDeposit,
    Decoration,
    ShoreFish,
    DeepFish,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    pub geographic_height_centimeters: i32,
    pub game_height_level: i16,
    pub surface: TileSurface,
    pub material: GroundMaterial,
    pub biome: Biome,
    pub vegetation_provenance: Provenance,
    pub water: WaterKind,
    pub elevation_provenance: Provenance,
    pub water_provenance: Provenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hydrology_observation: Option<HydrologyObservation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modern_land_cover_class: Option<u8>,
    pub passable: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResourceNode {
    pub id: u64,
    pub tile: TileCoord,
    pub kind: ResourceKind,
    pub object: ObjectKind,
    pub initial_amount: u16,
    pub visual_variant: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Chunk {
    pub x: i32,
    pub y: i32,
    pub tiles: Vec<Tile>,
    pub resources: Vec<ResourceNode>,
}

#[derive(Clone, Debug)]
pub struct MapChunkGenerator {
    geography_key: [u8; 32],
    procedural_seed: u64,
    width_tiles: i32,
    elevation: Option<Arc<PreparedElevation>>,
    water: Option<Arc<PreparedWater>>,
    biome: Option<Arc<PreparedBiome>>,
    historical_land_use: Option<Arc<HistoricalLandUse>>,
    /// Centre latitude (1e-7 degrees) and ground millimetres per tile.
    latitude: Option<(i32, u64)>,
    provider: Option<Arc<dyn EnvironmentPageProvider>>,
    provider_environment: Option<Arc<PreparedEnvironment>>,
    provider_compression: Option<Ratio>,
    river_queries: Arc<std::sync::Mutex<provider::rivers::Cache>>,
    /// Memo of composed tile answers; every builder that changes inputs resets it.
    derived: Arc<walk_cache::DerivedCaches>,
    /// Loose rock piles; only fixture worlds with hand-placed layouts disable them.
    loose_rocks: bool,
}

impl MapChunkGenerator {
    pub fn new(geography_key: [u8; 32], procedural_seed: u64, width_tiles: i32) -> Self {
        Self {
            geography_key,
            procedural_seed,
            width_tiles,
            elevation: None,
            water: None,
            biome: None,
            historical_land_use: None,
            latitude: None,
            provider: None,
            provider_environment: None,
            provider_compression: None,
            river_queries: Arc::default(),
            derived: Default::default(),
            loose_rocks: true,
        }
    }

    /// Grows no loose rock piles, for fixture worlds whose hand-placed layouts
    /// assume open ground. Ordinary package play keeps loose rocks enabled.
    pub fn without_loose_rocks(mut self) -> Self {
        self.loose_rocks = false;
        self.derived = Default::default();
        self
    }

    /// Share immutable landscape inputs while giving a bounded query worker
    /// its own memo tables. Parallel neighbor scans must not contend on, or
    /// evict, one another's direct-mapped water entries. Pages are not kept.
    pub fn fork_queries(&self) -> Self {
        let mut worker = self.clone();
        worker.river_queries = Arc::default();
        worker.derived = Default::default();
        worker
    }

    /// Binds an immutable page provider without retaining a complete page
    /// vector. The provider owns source access and residency; this generator
    /// retains metadata, deterministic inputs and a bounded derived water cache.
    pub fn with_page_provider(
        mut self,
        compression: Ratio,
        environment: PreparedEnvironment,
        provider: Arc<dyn EnvironmentPageProvider>,
    ) -> Result<Self, EnvironmentError> {
        environment.validate()?;
        if environment.samples_per_axis == 0 {
            return Err(EnvironmentError::InvalidPyramid);
        }
        self.river_queries = Arc::default();
        self.derived = Default::default();
        self.provider = Some(provider);
        self.provider_environment = Some(Arc::new(environment));
        self.provider_compression = Some(compression);
        Ok(self)
    }

    /// Binds verified level-zero elevation pages to this otherwise pure terrain
    /// query. Callers retain page loading in an adapter and pass only the
    /// complete page set for the immutable package.
    pub fn with_prepared_elevation(
        self,
        compression: Ratio,
        environment: &PreparedEnvironment,
        pages: Vec<ElevationPage>,
    ) -> Result<Self, EnvironmentError> {
        validate_vector_environment(environment)?;
        let level_zero = crate::environment::level_zero_pages(environment, pages)?;
        Ok(Self {
            geography_key: self.geography_key,
            procedural_seed: self.procedural_seed,
            width_tiles: self.width_tiles,
            elevation: Some(Arc::new(PreparedElevation::verified(
                environment.samples_per_axis,
                compression,
                level_zero,
            ))),
            water: self.water,
            biome: self.biome,
            historical_land_use: self.historical_land_use,
            latitude: self.latitude,
            provider: self.provider,
            provider_environment: self.provider_environment,
            provider_compression: self.provider_compression,
            river_queries: self.river_queries,
            derived: Default::default(),
            loose_rocks: self.loose_rocks,
        })
    }

    /// Binds independently prepared water coverage to a terrain query. A
    /// missing water pyramid is valid only when no pages were supplied.
    pub fn with_prepared_water(
        self,
        environment: &PreparedEnvironment,
        pages: Vec<WaterPage>,
    ) -> Result<Self, EnvironmentError> {
        validate_vector_environment(environment)?;
        let Some(field) = &environment.water else {
            return pages
                .is_empty()
                .then_some(self)
                .ok_or(EnvironmentError::InvalidPyramid);
        };
        let level_zero = level_zero_water_pages(field, pages)?;
        Ok(Self {
            geography_key: self.geography_key,
            procedural_seed: self.procedural_seed,
            width_tiles: self.width_tiles,
            elevation: self.elevation,
            water: Some(Arc::new(PreparedWater::new(
                environment
                    .water_samples_per_axis()
                    .ok_or(EnvironmentError::InvalidPyramid)?,
                level_zero,
            ))),
            biome: self.biome,
            historical_land_use: self.historical_land_use,
            latitude: self.latitude,
            provider: self.provider,
            provider_environment: self.provider_environment,
            provider_compression: self.provider_compression,
            river_queries: self.river_queries,
            derived: Default::default(),
            loose_rocks: self.loose_rocks,
        })
    }

    /// Binds source potential-biome classes to a terrain query. Zero and
    /// unrecognized source classes deliberately retain the procedural fallback.
    pub fn with_prepared_biomes(
        self,
        environment: &PreparedEnvironment,
        pages: Vec<PotentialBiomePage>,
    ) -> Result<Self, EnvironmentError> {
        validate_vector_environment(environment)?;
        let Some(field) = &environment.vegetation else {
            return pages
                .is_empty()
                .then_some(self)
                .ok_or(EnvironmentError::InvalidPyramid);
        };
        let level_zero = level_zero_biome_pages(field, pages)?;
        Ok(Self {
            geography_key: self.geography_key,
            procedural_seed: self.procedural_seed,
            width_tiles: self.width_tiles,
            elevation: self.elevation,
            water: self.water,
            biome: Some(Arc::new(PreparedBiome::new(
                environment
                    .vegetation_samples_per_axis()
                    .ok_or(EnvironmentError::InvalidPyramid)?,
                level_zero,
            ))),
            historical_land_use: self.historical_land_use,
            latitude: self.latitude,
            provider: self.provider,
            provider_environment: self.provider_environment,
            provider_compression: self.provider_compression,
            river_queries: self.river_queries,
            derived: Default::default(),
            loose_rocks: self.loose_rocks,
        })
    }

    /// Binds verified HYDE 600 AD land-use fields to the terrain query.
    pub fn with_historical_land_use(
        self,
        environment: &PreparedEnvironment,
        pages: Vec<HistoricalLandUsePage>,
    ) -> Result<Self, EnvironmentError> {
        validate_vector_environment(environment)?;
        let Some(field) = &environment.historical_land_use else {
            return pages
                .is_empty()
                .then_some(self)
                .ok_or(EnvironmentError::InvalidPyramid);
        };
        let level_zero = level_zero_land_use_pages(field, pages)?;
        Ok(Self {
            geography_key: self.geography_key,
            procedural_seed: self.procedural_seed,
            width_tiles: self.width_tiles,
            elevation: self.elevation,
            water: self.water,
            biome: self.biome,
            historical_land_use: Some(Arc::new(HistoricalLandUse::new(
                environment
                    .historical_samples_per_axis()
                    .ok_or(EnvironmentError::InvalidPyramid)?,
                level_zero,
            ))),
            latitude: self.latitude,
            provider: self.provider,
            provider_environment: self.provider_environment,
            provider_compression: self.provider_compression,
            river_queries: self.river_queries,
            derived: Default::default(),
            loose_rocks: self.loose_rocks,
        })
    }

    pub fn tile_at(&self, tile: TileCoord) -> Option<Tile> {
        self.tile_at_with_cancel(tile, &|| false).ok().flatten()
    }

    /// Geographic elevation only: no resources, water, cliff art or vegetation
    /// composition. Suitable for bounded relief surveys, never for passability.
    pub fn geographic_height_at_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<i32>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if tile.x < 0 || tile.y < 0 || tile.x >= self.width_tiles || tile.y >= self.width_tiles {
            return Ok(None);
        }
        let height = if let Some(environment) = &self.provider_environment
            && environment.samples_per_axis > 0
        {
            provider::sample_bilinear_elevation(
                self,
                tile.x,
                tile.y,
                environment.samples_per_axis,
                elevation::AxisPosition::TileCenter,
                cancelled,
            )?
        } else {
            self.elevation
                .as_ref()
                .and_then(|field| field.height_at(tile, self.width_tiles))
                .unwrap_or_else(|| fallback::fallback_height(self, tile))
        };
        Ok(Some(height))
    }

    /// Fallible composed tile query. A provider failure is never mapped to
    /// procedural terrain or an absent successful tile.
    pub fn tile_at_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Tile>, EnvironmentPageError> {
        self.memoized_point(tile, cancelled)
            .map(|point| point.map(|(terrain, _)| terrain))
    }

    pub fn chunk(&self, x: i32, y: i32) -> Result<Chunk, EnvironmentPageError> {
        self.chunk_with_cancel(x, y, &|| false)
    }

    /// Physical projection of the composed chunk: terrain and resource nodes
    /// without appearance, visual families or decorations.
    pub fn chunk_with_cancel(
        &self,
        x: i32,
        y: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Chunk, EnvironmentPageError> {
        let scene = self.physical_chunk_with_cancel(x, y, cancelled)?;
        Ok(Chunk {
            x,
            y,
            tiles: scene.tiles.into_iter().map(|tile| tile.terrain).collect(),
            resources: scene
                .resources
                .into_iter()
                .map(|resource| resource.node)
                .collect(),
        })
    }
}

fn quantize_game_height(height: i32, compression: Ratio) -> i16 {
    let game_height = i64::from(height).saturating_mul(i64::from(compression.denominator))
        / (i64::from(ELEVATION_LEVEL_CENTIMETERS) * i64::from(compression.numerator));
    game_height.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}

const fn compression_fallback() -> Ratio {
    Ratio {
        numerator: 1,
        denominator: 1,
    }
}

fn resource_id(tile: TileCoord, slot: u8) -> u64 {
    ((tile.y as u64) << 19) | ((tile.x as u64) << 1) | u64::from(slot)
}

fn unsigned_noise(key: [u8; 32], domain: &[u8], x: i32, y: i32) -> u64 {
    coordinate_hash(&key, domain, x, y, &[])
}

// All callers use bounded internal domain labels. Hash the same concatenated
// bytes once instead of constructing and updating a streaming hasher per cell.
fn coordinate_hash(key: &[u8; 32], domain: &[u8], x: i32, y: i32, suffix: &[u8]) -> u64 {
    let mut bytes = [0; 128];
    let n = domain.len();
    let input = &mut bytes[..n + 8 + suffix.len()];
    input[..n].copy_from_slice(domain);
    input[n..n + 4].copy_from_slice(&x.to_le_bytes());
    input[n + 4..n + 8].copy_from_slice(&y.to_le_bytes());
    input[n + 8..].copy_from_slice(suffix);
    let hash = blake3::keyed_hash(key, input);
    u64::from_le_bytes(hash.as_bytes()[..8].try_into().unwrap_or([0; 8]))
}

fn signed_noise(key: [u8; 32], domain: &[u8], x: i32, y: i32) -> i32 {
    (unsigned_noise(key, domain, x, y) % 4_001) as i32 - 2_000
}

#[cfg(test)]
mod tests;
