#[cfg(test)]
use super::hydrology_sampling::vector_features;
use super::{
    GeodataError, HydrologyPage, MapRequest, ModernLandCoverPage, OpenTile, PAGE,
    RiverTopologyGrid, Tile, WORLD_COVER_NODATA, WORLD_COVER_PERMANENT_WATER, WORLD_COVER_WETLAND,
    hydrology_sampling::{
        VectorSelection, open_vector_source, projected_query_bounds, sample_worldcover_page,
        vector_features_with, visit_lake_batches,
    },
};
use aoe_map::{HydrologyEvidenceMethod, HydrologyKind};
use gdal::Dataset;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[path = "sampler/channels.rs"]
mod channels;
#[path = "sampler/density.rs"]
mod density;
#[path = "sampler/lakes.rs"]
mod lakes;
#[path = "sampler/schedule.rs"]
mod schedule;
#[path = "sampler/topology.rs"]
mod topology;
use lakes::rasterize_lakes;
use schedule::{PageOutput, Projections, Reopen};
use topology::{
    RiverCellProjection, RiverIndex, RiverReachMetadata, meters_to_centimeters, reach_metadata,
};

// Per-phase CPU timers for water sampling, reset per preparation and only
// printed under AOE_PREP_TRACE (one atomic add per phase per page).
static T_LAKES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static T_RIVERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static T_WORLDCOVER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static T_CLASSIFY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static T_CHANNELS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static T_RIVER_FEATURES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static T_LAKE_BATCHES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn t_add(counter: &std::sync::atomic::AtomicU64, started: std::time::Instant) {
    counter.fetch_add(
        started.elapsed().as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
}

#[cfg(test)]
pub(crate) fn offline_vector_pages(
    request: MapRequest,
    axis: u16,
    ocean: Vec<u8>,
) -> (
    Vec<HydrologyPage>,
    Vec<ModernLandCoverPage>,
    Option<RiverTopologyGrid>,
) {
    pipeline_tests::offline_vector_pages(request, axis, ocean)
}

pub(super) struct Sampler {
    request: MapRequest,
    axis: u16,
    tiles: Vec<OpenTile>,
    ocean: Vec<u8>,
    lakes: Dataset,
    rivers: Vec<Dataset>,
    river_reaches: BTreeMap<u32, RiverReachMetadata>,
    river_cells: Vec<Option<RiverCellProjection>>,
    river_topology: Option<RiverTopologyGrid>,
    /// How extra worker threads open their own handles (GDAL datasets are not
    /// shared across threads). `None` samples every page on this thread.
    reopen: Option<Reopen>,
}

impl Sampler {
    pub(super) fn new(
        request: MapRequest,
        axis: u16,
        tiles: Vec<Tile>,
        ocean: Vec<u8>,
        lakes_path: &Path,
        rivers_path: &[(PathBuf, String)],
    ) -> Result<Self, GeodataError> {
        if tiles.is_empty() {
            return Err(GeodataError::Preparation(
                "no WorldCover tile intersects the request",
            ));
        }
        Self::open(request, axis, tiles, ocean, lakes_path, rivers_path)
    }

    pub(super) fn new_vectors(
        request: MapRequest,
        axis: u16,
        ocean: Vec<u8>,
        lakes_path: &Path,
        rivers_path: &[(PathBuf, String)],
    ) -> Result<Self, GeodataError> {
        Self::open(request, axis, Vec::new(), ocean, lakes_path, rivers_path)
    }

    fn open(
        request: MapRequest,
        axis: u16,
        tiles: Vec<Tile>,
        ocean: Vec<u8>,
        lakes_path: &Path,
        rivers_path: &[(PathBuf, String)],
    ) -> Result<Self, GeodataError> {
        if ocean.len() != usize::from(axis).pow(2) {
            return Err(GeodataError::Preparation(
                "resampled ocean coverage does not match the hydrology grid",
            ));
        }
        let reopen = Reopen {
            tiles: tiles.clone(),
            lakes: lakes_path.to_path_buf(),
            rivers: rivers_path.to_vec(),
        };
        let tiles = tiles
            .into_iter()
            .map(|tile| {
                Ok(OpenTile {
                    latitude: tile.latitude,
                    longitude: tile.longitude,
                    dataset: Dataset::open(&tile.path)?,
                })
            })
            .collect::<Result<Vec<_>, GeodataError>>()?;
        let lakes = open_vector_source(lakes_path, super::LAKES_MEMBER)?;
        let rivers = rivers_path
            .iter()
            .map(|(path, member)| open_vector_source(path, member))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            request,
            axis,
            tiles,
            ocean,
            lakes,
            rivers,
            river_reaches: BTreeMap::new(),
            river_cells: vec![None; usize::from(axis).pow(2)],
            river_topology: None,
            reopen: Some(reopen),
        })
    }

    pub(super) fn pages(
        &mut self,
    ) -> Result<(Vec<HydrologyPage>, Vec<ModernLandCoverPage>), GeodataError> {
        self.pages_cancelled(&std::sync::atomic::AtomicBool::new(false))
    }

    pub(super) fn pages_cancelled(
        &mut self,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<(Vec<HydrologyPage>, Vec<ModernLandCoverPage>), GeodataError> {
        for counter in [
            &T_LAKES,
            &T_RIVERS,
            &T_WORLDCOVER,
            &T_CLASSIFY,
            &T_CHANNELS,
            &T_RIVER_FEATURES,
            &T_LAKE_BATCHES,
        ] {
            counter.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        let mut coordinates = Vec::new();
        for y in (0..self.axis).step_by(usize::from(PAGE)) {
            for x in (0..self.axis).step_by(usize::from(PAGE)) {
                coordinates.push((x, y));
            }
        }
        let outputs = self.sample_pages(&coordinates, cancelled)?;
        let mut hydrology = Vec::with_capacity(coordinates.len());
        let mut land_cover = Vec::with_capacity(coordinates.len());
        let mut kept_river_ids = BTreeSet::new();
        // Merge strictly in page order: the reach cap and the first error
        // keep their sequential meaning whatever the thread count.
        for output in outputs {
            let output = output?;
            for (id, metadata) in output.reaches {
                self.record_reach(id, metadata)?;
            }
            for (index, projection) in output.cells {
                self.river_cells[index] = Some(projection);
            }
            kept_river_ids.extend(output.kept_river_ids);
            hydrology.push(output.hydrology);
            land_cover.push(output.land_cover);
        }
        self.river_topology = self.resolve_river_topology()?;
        if crate::preparation_progress::tracing_enabled()
            && let Ok(estimate) = self.request.estimate()
        {
            let land = density::land_area_km2(
                self.request,
                estimate.effective_side_meters,
                self.axis,
                &self.ocean,
            );
            let reaches = kept_river_ids.len();
            let per_thousand = if land > 0.0 {
                reaches as f64 * 1000.0 / land
            } else {
                0.0
            };
            crate::preparation_progress::trace_mark(&format!(
                "river density reaches={reaches} land_km2={land:.2} reaches_per_1000_km2={per_thousand:.4}"
            ));
            let s = |c: &std::sync::atomic::AtomicU64| {
                c.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e9
            };
            crate::preparation_progress::trace_mark(&format!(
                "page phases cpu-s lakes={:.1} rivers_query={:.1} worldcover={:.1} classify_incl_wc={:.1} channels={:.1} river_features={} lake_features={}",
                s(&T_LAKES),
                s(&T_RIVERS),
                s(&T_WORLDCOVER),
                s(&T_CLASSIFY),
                s(&T_CHANNELS),
                T_RIVER_FEATURES.load(std::sync::atomic::Ordering::Relaxed),
                T_LAKE_BATCHES.load(std::sync::atomic::Ordering::Relaxed)
            ));
        }
        Ok((hydrology, land_cover))
    }

    pub(super) fn take_river_topology(
        &mut self,
    ) -> Result<Option<RiverTopologyGrid>, GeodataError> {
        Ok(self.river_topology.take())
    }

    fn page(
        &mut self,
        x: u16,
        y: u16,
        projections: &Projections,
    ) -> Result<PageOutput, GeodataError> {
        let width = (self.axis - x).min(PAGE) as u8;
        let height = (self.axis - y).min(PAGE) as u8;
        let side = self
            .request
            .estimate()
            .map_err(|_| GeodataError::Preparation("invalid request estimate"))?
            .effective_side_meters as f64;
        let spacing = side / f64::from(self.axis);
        let transform = &projections.local_to_wgs84;
        let mut east = Vec::with_capacity(usize::from(width) * usize::from(height));
        let mut north = Vec::with_capacity(east.capacity());
        for row in 0..u16::from(height) {
            for column in 0..u16::from(width) {
                east.push(-side / 2.0 + (f64::from(x + column) + 0.5) * spacing);
                north.push(side / 2.0 - (f64::from(y + row) + 0.5) * spacing);
            }
        }
        let mut longitude = east.clone();
        let mut latitude = north.clone();
        transform
            .transform_coords(&mut longitude, &mut latitude, &mut [])
            .map_err(|_| GeodataError::Coordinate)?;
        // Query the full projected page and channel halo, not just the
        // sample-centre box: a parallel river can lie between the last
        // centre and the page edge.
        let halo = side
            / self
                .request
                .estimate()
                .map_err(|_| GeodataError::Projection)?
                .tiles_per_side as f64
            * 6.0;
        let west = -side / 2.0 + f64::from(x) * spacing - halo;
        let right = -side / 2.0 + (f64::from(x) + f64::from(width)) * spacing + halo;
        let top = side / 2.0 - f64::from(y) * spacing + halo;
        let bottom = side / 2.0 - (f64::from(y) + f64::from(height)) * spacing - halo;
        let bounds = projected_query_bounds(
            [west, bottom, right, top],
            transform,
            self.request.is_whole_world().then_some(side),
        )?;
        // The global overview samples at about 20 km. Subpixel lakes at that
        // scale can otherwise occupy a full sample and overload dense pages.
        let minimum_area_km2 = self
            .request
            .is_whole_world()
            .then(|| (spacing / 1_000.0).powi(2) / 16.0);
        let mut lake_kinds = vec![None; east.len()];
        let t_lakes = std::time::Instant::now();
        visit_lake_batches(
            &self.lakes,
            &bounds,
            &projections.wgs84_to_local,
            minimum_area_km2,
            &mut |features| {
                T_LAKE_BATCHES
                    .fetch_add(features.len() as u64, std::sync::atomic::Ordering::Relaxed);
                let sampled = rasterize_lakes(
                    features,
                    usize::from(width),
                    usize::from(height),
                    east[0] - spacing / 2.0,
                    north[0] + spacing / 2.0,
                    spacing,
                )?;
                for (destination, source) in lake_kinds.iter_mut().zip(sampled) {
                    if destination.is_none() {
                        *destination = source;
                    }
                }
                Ok(())
            },
        )?;
        t_add(&T_LAKES, t_lakes);
        let tiles_per_side = self
            .request
            .estimate()
            .map_err(|_| GeodataError::Preparation("invalid river scale"))?
            .tiles_per_side;
        let t_rivers = std::time::Instant::now();
        let river_features = vector_features_with(
            &self.rivers,
            &bounds,
            &projections.wgs84_to_local,
            river_selection(),
        )?;
        t_add(&T_RIVERS, t_rivers);
        T_RIVER_FEATURES.fetch_add(
            river_features.len() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        let reaches = river_features
            .iter()
            .filter_map(|feature| feature.river_reach.as_ref().and_then(reach_metadata))
            .collect::<Vec<_>>();
        let mut cells = Vec::new();
        let t_wc = std::time::Instant::now();
        let classes = if self.tiles.is_empty() {
            // Explicit vector-only mode: zero is unobserved, never inferred land.
            vec![WORLD_COVER_NODATA; longitude.len()]
        } else {
            sample_worldcover_page(&self.tiles, &longitude, &latitude)?
        };
        t_add(&T_WORLDCOVER, t_wc);
        let mut river_index = RiverIndex::build(
            &river_features,
            east[0] - spacing / 2.0,
            north[0] + spacing / 2.0,
            spacing,
            usize::from(width),
            usize::from(height),
        );
        let mut kinds = Vec::with_capacity(east.len());
        let mut methods = Vec::with_capacity(east.len());
        for (index, (&local_east, &local_north)) in east.iter().zip(&north).enumerate() {
            let class = classes[index];
            let global_index = (usize::from(y) + index / usize::from(width))
                * usize::from(self.axis)
                + usize::from(x)
                + index % usize::from(width);
            let ocean = self.ocean[global_index] >= 50;
            let lake = lake_kinds[index];
            let river = if let Some((feature, station)) =
                river_index.nearest(local_east, local_north, spacing)
            {
                let reach = feature
                    .river_reach
                    .as_ref()
                    .ok_or(GeodataError::Preparation("selected river has no reach"))?;
                let offset = meters_to_centimeters(station).ok_or(GeodataError::Preparation(
                    "HydroRIVERS line distance is invalid",
                ))?;
                cells.push((
                    global_index,
                    RiverCellProjection {
                        reach_id: reach.id,
                        distance_from_start_centimeters: offset,
                    },
                ));
                true
            } else {
                false
            };
            let (kind, method) = classify_evidence(ocean, lake, river, class);
            kinds.push(kind as u8);
            methods.push(method as u8);
        }
        t_add(&T_CLASSIFY, t_wc);
        let t_chan = std::time::Instant::now();
        let mut kept_river_ids = crate::preparation_progress::tracing_enabled().then(Vec::new);
        let river_segments = channels::segments(
            &river_features,
            side,
            tiles_per_side,
            [
                east[0] - spacing / 2.0,
                *north.last().ok_or(GeodataError::Projection)? - spacing / 2.0,
                *east.last().ok_or(GeodataError::Projection)? + spacing / 2.0,
                north[0] + spacing / 2.0,
            ],
            kept_river_ids.as_mut(),
        )?;
        t_add(&T_CHANNELS, t_chan);
        Ok(PageOutput {
            reaches,
            cells,
            kept_river_ids: kept_river_ids.unwrap_or_default(),
            hydrology: HydrologyPage {
                river_segments,
                level: 0,
                x: x / PAGE,
                y: y / PAGE,
                width,
                height,
                kind: kinds,
                method: methods,
                water_model: None,
            },
            land_cover: ModernLandCoverPage {
                level: 0,
                x: x / PAGE,
                y: y / PAGE,
                width,
                height,
                worldcover_class: classes,
            },
        })
    }
}

fn classify_evidence(
    ocean: bool,
    lake: Option<HydrologyKind>,
    river: bool,
    worldcover_class: u8,
) -> (HydrologyKind, HydrologyEvidenceMethod) {
    if ocean {
        (HydrologyKind::Ocean, HydrologyEvidenceMethod::OverviewOcean)
    } else if let Some(kind) = lake {
        (kind, HydrologyEvidenceMethod::HydroLakesExtent)
    } else if river {
        (
            HydrologyKind::River,
            HydrologyEvidenceMethod::HydroRiversBufferedCorridor,
        )
    } else if matches!(worldcover_class, WORLD_COVER_WETLAND | 95) {
        (
            HydrologyKind::Shallow,
            HydrologyEvidenceMethod::WorldCoverClass,
        )
    } else if worldcover_class == WORLD_COVER_PERMANENT_WATER {
        (
            HydrologyKind::UnknownWater,
            HydrologyEvidenceMethod::WorldCoverClass,
        )
    } else if worldcover_class == WORLD_COVER_NODATA {
        (HydrologyKind::NoEvidence, HydrologyEvidenceMethod::None)
    } else {
        (
            HydrologyKind::Land,
            HydrologyEvidenceMethod::WorldCoverClass,
        )
    }
}

#[cfg(test)]
#[path = "tests/evidence_precedence.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/sampler.rs"]
mod pipeline_tests;

/// Rivers of one page above the fixed floor, strongest first. Ranked selection
/// keeps the page inside its feature budget however large the map's pages are.
pub(super) fn river_selection() -> VectorSelection {
    VectorSelection::Rivers {
        minimum_discharge: channels::MINIMUM_RIVER_DISCHARGE_CMS,
        prioritize: true,
    }
}
