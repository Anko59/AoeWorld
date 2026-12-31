//! Deterministic, environment-independent geographic map contracts.
mod fast_hash;
pub use fast_hash::{FastHasher, FastMap, FastSet};
mod biome;
mod biome_rules;
mod environment;
#[path = "environment/root.rs"]
mod page_root;
pub use page_root::{PageLayer, PageRootBuilder};
mod generator;
#[path = "terrain/landscape/parcels.rs"]
pub mod historical_parcels;
mod land_use;
#[path = "terrain/landscape/ecology.rs"]
pub mod landscape_ecology;
#[path = "terrain/landscape/patches.rs"]
pub mod landscape_patches;
mod navigation;
mod overlay;
mod package;
mod request;
mod terrain;
mod water;
mod wire;

pub use biome_rules::Biome;
pub use environment::{
    ENVIRONMENT_PAGE_SAMPLES, ElevationPage, EnvironmentError, EnvironmentPage,
    EnvironmentPageError, EnvironmentPageKey, EnvironmentPageProvider, FORD_SPACING_UNITS,
    FieldPyramid, GeographicWaterPatch, HYDROLAKES_SOURCE_ID, HYDROLOGY_WATER_MODEL_VERSION,
    HydrologyEvidenceIndex, HydrologyEvidenceMethod, HydrologyEvidencePage, HydrologyKind,
    HydrologyObservation, HydrologyWaterModelIndex, HydrologyWaterModelPage, HydrologyWaterPolicy,
    LANDSCAPE_OVERVIEW_SAMPLES_PER_AXIS, LANDSCAPE_OVERVIEW_SOURCE_LOCKS,
    MAX_ENVIRONMENT_SAMPLES_PER_AXIS, MAX_FORD_WIDTH_UNITS,
    MAX_HYDROLOGY_EVIDENCE_SAMPLES_PER_AXIS, MAX_RIVER_SEGMENTS_PER_PAGE, MAX_RIVER_WIDTH_UNITS,
    MAX_WADEABLE_WIDTH_UNITS, MAX_WATER_CORRECTION_BYTES, MAX_WATER_CORRECTIONS,
    MIN_RIVER_WIDTH_UNITS, MODELLING_GRID_LIMIT, ModernLandCoverPage, OverviewFieldAxes,
    OverviewHydrologyMode, PotentialBiomePage, PreparedEnvironment, PyramidLevel,
    RIVER_DENSITY_PREPROCESSING, RiverSegment, VECTOR_HYDROLOGY_SOURCE_LOCKS,
    WATER_CORRECTION_SCHEMA_VERSION, WATER_CORRECTION_TARGET_YEAR_CE, WORLD_COVER_OBSERVATION_YEAR,
    WaterCorrectionDocument, WaterCorrectionOperation, WaterCorrectionProjection,
    WaterCorrectionVertex, WaterFlowDirection, WaterModelProvenance, WaterPage,
    is_hydrorivers_lock, is_vector_hydrology_lock, ordered_biome_page_root,
    ordered_hydrology_page_root, ordered_modern_land_cover_page_root, ordered_page_root,
    ordered_water_page_root, overview_base_lock_count,
};
pub use land_use::{
    HistoricalCoverage, HistoricalLandUseObservation, HistoricalLandUsePage,
    ordered_land_use_page_root,
};
pub use navigation::{
    ANY_PLAYER, DEFAULT_HIERARCHY_EXPANSIONS, DIAGONAL_COST, HierarchicalOutcome, LandBucket,
    MAX_ROUTE_PLANNER_NODES, MAX_ROUTE_PLANNER_WORK, MAX_ROUTE_SEGMENT_TILES, MAX_ROUTE_TILES,
    MapRegionGround, March, MovementOutcome, NAVIGATION_FORMAT_VERSION, NavigationChunk,
    NavigationSnapshot, NavigationStorage, ORTHOGONAL_COST, Path, PortalAnswers,
    ROUTE_LEG_COMMIT_WORK, ROUTE_LEG_PROGRESS_TILES, RegionChunk, RegionGround, RegionReachability,
    RegionStats, RegionTile, RegionVisit, Regions, RoadWay, Rounds, RouteGroundCache,
    RouteOriginPocket, RoutePlanner, RoutePlannerPoll, RouteStepMasks, RouteTerrain,
    STEP_MASK_WALKABLE, Spread, StepMask, WalkingField, clipped_region_labels, find_path,
    find_path_with_overlay, hierarchical_route, hierarchical_route_with_overlay,
    navigation_checksum, route_neighbor_clear, step_index, straight_cost, walking_field,
};
pub use overlay::{
    Depletion, MAX_OBSTACLE_TILES, MAX_RESOURCE_OVERLAY_CHANGES, MAX_STARTING_NODES,
    RESOURCE_OVERLAY_SCHEMA_VERSION, ResourceChange, ResourceOverlay, ResourceOverlayError,
    ResourceOverlaySnapshot,
};
pub use package::provinces::{
    ChunkRun, CrossingKind, MAX_PROVINCE_ATLAS_BYTES, MAX_PROVINCE_VIEW_BYTES, Province,
    ProvinceAtlas, ProvinceCrossing, ProvinceFileError, ProvinceLabel, ProvinceLayout,
    ProvinceNeighbor, ProvinceView,
};
pub use package::{
    EnvironmentalProvenance, LayerProvenance, MapPackage, MapPackageError, PreparationNote,
    ProjectionMetadata, SourceLock, VerticalDatum,
};
pub use request::{
    MapEstimate, MapRequest, MapRequestError, Ratio, ReconstructionProfile, WHOLE_WORLD_SIDE_METERS,
};
pub use terrain::{
    Chunk, DecorationFamily, EcologicalPalette, EdgePassability, GroundMaterial,
    LandscapeAppearance, LandscapeChunk, LandscapeDecoration, LandscapePoint, LandscapePolicy,
    LandscapeResource, LandscapeSample, LandscapeTile, MapChunkGenerator, NativeExposure,
    NativeHeightBand, NavigationPhase, NavigationProbe, NavigationSpan, NavigationTarget,
    ObjectKind, Provenance, RasterSurface, ResourceKind, ResourceNode, ResourceVisualFamily,
    SurfaceDiagonal, SurfaceKind, Tile, TileSurface, WALK_CACHE_MAX_BYTES, WalkCell, WaterKind,
};
pub use wire::{CHUNK_FORMAT_VERSION, CompactChunk, CompactChunkError, MAX_DECODED_CHUNK_BYTES};

pub const CHUNK_TILES: i32 = 32;
/// The only package schema. Before v1.0 formats change in place: there is no
/// reader for earlier schemas and local packages are regenerated instead.
pub const MAP_SCHEMA_VERSION: u16 = 2;
/// Generator namespace used by existing terrain inputs. Package layout has
/// its own version and does not change the terrain geography key.
pub const MAP_GENERATOR_VERSION: u16 = 1;
pub const GAME_TILE_METERS: u32 = 2;
pub const ELEVATION_LEVEL_CENTIMETERS: i32 = 100;
pub const REFERENCE_WALK_METERS_PER_SECOND_NUMERATOR: u32 = 7;
pub const REFERENCE_WALK_METERS_PER_SECOND_DENOMINATOR: u32 = 6;
pub const CAVALRY_METERS_PER_SECOND: u32 = 3;
/// The only deterministic generation recipe: the composed landscape. It is part
/// of canonical package identity; packages naming another value are rejected.
/// Fish start with larger shoals. The new identity also invalidates baked
/// navigation resource records and cached chunks with the old amounts.
pub const GENERATION_RECIPE_VERSION: u16 = 6;
/// The recipe before the sculpted relief, still read so that the game running
/// on it keeps its ground. It goes when that game ends.
pub const UNSCULPTED_RECIPE_VERSION: u16 = 5;
