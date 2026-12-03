//! Height bounds must come out of the opening scan, which has just decoded
//! every page: no page is read a second time for them.
use super::super::page_residency;
use super::stored::{publish, served_bounds, started};
use crate::{AppState, map_store::PageResidency};
use aoe_map::{
    ENVIRONMENT_PAGE_SAMPLES, ElevationPage, EnvironmentPage, EnvironmentPageError,
    EnvironmentPageKey, EnvironmentPageProvider, EnvironmentalProvenance, FieldPyramid,
    HydrologyEvidenceIndex, HydrologyEvidenceMethod, HydrologyEvidencePage, HydrologyKind,
    HydrologyWaterModelIndex, HydrologyWaterModelPage, HydrologyWaterPolicy, MAP_GENERATOR_VERSION,
    MapPackage, MapRequest, ModernLandCoverPage, PageLayer, PreparedEnvironment,
    ProjectionMetadata, PyramidLevel, Ratio, WORLD_COVER_OBSERVATION_YEAR, WaterFlowDirection,
    WaterModelProvenance, ordered_hydrology_page_root, ordered_modern_land_cover_page_root,
    ordered_page_root,
};
use std::{
    fs,
    sync::{Arc, atomic::AtomicBool},
};

const SIDE: u16 = ENVIRONMENT_PAGE_SAMPLES as u16;

/// One synthetic package: heights by (level, x, y), surfaces by (x, y).
struct Case {
    compression: (u32, u32),
    elevation_axis: u16,
    height: fn(u8, u16, u16) -> i32,
    evidence: Option<Evidence>,
}

struct Evidence {
    axis: u16,
    modeled: bool,
    surface: fn(u16, u16) -> Option<i32>,
}

fn span(axis: u16, page: u16) -> u8 {
    (axis - page * SIDE).min(SIDE) as u8
}

/// The samples of one page in storage order.
fn samples(axis: u16, x: u16, y: u16) -> impl Iterator<Item = (u16, u16)> {
    (0..u16::from(span(axis, y))).flat_map(move |dy| {
        (0..u16::from(span(axis, x))).map(move |dx| (x * SIDE + dx, y * SIDE + dy))
    })
}

fn grid(axis: u16) -> impl Iterator<Item = (u16, u16)> {
    let count = axis.div_ceil(SIDE);
    (0..count).flat_map(move |y| (0..count).map(move |x| (x, y)))
}

fn elevation(axis: u16, height: fn(u8, u16, u16) -> i32) -> (FieldPyramid, Vec<ElevationPage>) {
    let (mut levels, mut pages) = (Vec::new(), Vec::new());
    let (mut level, mut remaining) = (0, axis);
    loop {
        let of_level: Vec<ElevationPage> = grid(remaining)
            .map(|(x, y)| ElevationPage {
                level,
                x,
                y,
                width: span(remaining, x),
                height: span(remaining, y),
                geographic_height_centimeters: samples(remaining, x, y)
                    .map(|(x, y)| height(level, x, y))
                    .collect(),
            })
            .collect();
        levels.push(PyramidLevel {
            samples_per_axis: remaining,
            ordered_page_root: ordered_page_root(&of_level).expect("elevation root"),
        });
        pages.extend(of_level);
        if remaining == 1 {
            return (FieldPyramid { levels }, pages);
        }
        remaining = remaining.div_ceil(2);
        level += 1;
    }
}

fn hydrology_page(evidence: &Evidence, x: u16, y: u16) -> HydrologyEvidencePage {
    let surfaces: Vec<Option<i32>> = samples(evidence.axis, x, y)
        .map(|(x, y)| (evidence.surface)(x, y))
        .collect();
    let pick = |wet: u8, dry: u8| -> Vec<u8> {
        surfaces
            .iter()
            .map(|surface| if surface.is_some() { wet } else { dry })
            .collect()
    };
    let kind = pick(HydrologyKind::Lake as u8, HydrologyKind::Land as u8);
    HydrologyEvidencePage {
        level: 0,
        x,
        y,
        width: span(evidence.axis, x),
        height: span(evidence.axis, y),
        kind: kind.clone(),
        method: pick(
            HydrologyEvidenceMethod::HydroLakesExtent as u8,
            HydrologyEvidenceMethod::WorldCoverClass as u8,
        ),
        river_segments: Vec::new(),
        water_model: evidence.modeled.then(|| HydrologyWaterModelPage {
            kind,
            flow_direction: vec![WaterFlowDirection::Unknown as u8; surfaces.len()],
            provenance: pick(
                WaterModelProvenance::ModelledLakeSurface as u8,
                WaterModelProvenance::EvidenceOnly as u8,
            ),
            surface_level_centimeters: surfaces.clone(),
        }),
    }
}

fn evidence_index(
    request: MapRequest,
    evidence: &Evidence,
) -> (HydrologyEvidenceIndex, Vec<EnvironmentPage>) {
    let axis = evidence.axis;
    let hydrology: Vec<HydrologyEvidencePage> = grid(axis)
        .map(|(x, y)| hydrology_page(evidence, x, y))
        .collect();
    let land_cover: Vec<ModernLandCoverPage> = grid(axis)
        .map(|(x, y)| ModernLandCoverPage {
            level: 0,
            x,
            y,
            width: span(axis, x),
            height: span(axis, y),
            worldcover_class: vec![40; samples(axis, x, y).count()],
        })
        .collect();
    let index = HydrologyEvidenceIndex {
        samples_per_axis: axis,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        world_cover_year: WORLD_COVER_OBSERVATION_YEAR,
        policy: HydrologyWaterPolicy::HistoricalOverviewWithMappedNaturalWaterV1,
        hydrology_page_root: ordered_hydrology_page_root(&hydrology).expect("hydrology root"),
        modern_land_cover_page_root: ordered_modern_land_cover_page_root(&land_cover)
            .expect("land-cover root"),
        water_model: evidence.modeled.then(|| HydrologyWaterModelIndex {
            model_version: aoe_map::HYDROLOGY_WATER_MODEL_VERSION,
            samples_per_axis: axis,
            target_year_ce: aoe_map::WATER_CORRECTION_TARGET_YEAR_CE,
            correction_document: aoe_map::WaterCorrectionDocument::empty(request, axis)
                .expect("correction document"),
        }),
    };
    let pages = hydrology
        .into_iter()
        .map(EnvironmentPage::HydrologyEvidence)
        .chain(land_cover.into_iter().map(EnvironmentPage::ModernLandCover))
        .collect();
    (index, pages)
}

impl Case {
    fn build(&self) -> (MapPackage, Vec<EnvironmentPage>) {
        let (numerator, denominator) = self.compression;
        let request = MapRequest {
            requested_side_meters: (256 * u64::from(numerator) / u64::from(denominator)).max(250),
            compression: Ratio::new(numerator, denominator).expect("compression"),
            ..MapRequest::default()
        };
        let (pyramid, heights) = elevation(self.elevation_axis, self.height);
        let mut pages: Vec<EnvironmentPage> = heights
            .into_iter()
            .map(EnvironmentPage::Elevation)
            .collect();
        let hydrology_evidence = self.evidence.as_ref().map(|evidence| {
            let (index, typed) = evidence_index(request, evidence);
            pages.extend(typed);
            index
        });
        let package = MapPackage::with_prepared_environment(
            MAP_GENERATOR_VERSION,
            request,
            Vec::new(),
            ProjectionMetadata::default(),
            EnvironmentalProvenance::default(),
            PreparedEnvironment {
                samples_per_axis: self.elevation_axis,
                geographic_millimeters_per_sample: 1_000,
                page_samples: ENVIRONMENT_PAGE_SAMPLES,
                elevation: pyramid,
                hydrology_evidence,
                ..PreparedEnvironment::default()
            },
        )
        .expect("synthetic package");
        (package, pages)
    }
}

async fn open(state: &AppState, package: &MapPackage) -> Arc<PageResidency> {
    page_residency(state, package, Arc::new(AtomicBool::new(false)))
        .await
        .expect("open")
        .expect("a prepared package has pages")
}

/// Pages read since the package was opened, and pages its cache holds.
fn read_since_open(provider: &PageResidency) -> (u64, usize) {
    (provider.verified_page_loads(), provider.resident_pages())
}

/// Bounds read through the cache would fill its 128 pages and push out those a
/// running game is using.
#[tokio::test]
async fn bounds_leave_the_pages_a_game_is_using_in_the_cache() {
    let (package, pages) = Case {
        compression: (1, 1),
        elevation_axis: 1_024,
        height: |_, x, _| i32::from(x) * 100,
        evidence: None,
    }
    .build();
    let directory = tempfile::tempdir().expect("package directory");
    publish(directory.path(), &package, &pages);
    let state = started(directory.path());
    let provider = open(&state, &package).await;
    let in_use = [(0, 0), (7, 7), (15, 15)].map(|(x, y)| EnvironmentPageKey {
        layer: PageLayer::Elevation,
        level: 0,
        x,
        y,
    });
    let held = in_use.map(|key| provider.page(key, &|| false).expect("page in use"));
    assert_eq!(read_since_open(&provider), (3, 3));
    assert_eq!(served_bounds(&state, &package).await, Ok((0, 1_023)));
    for (key, page) in in_use.into_iter().zip(held) {
        let again = provider.page(key, &|| false).expect("page still in use");
        assert!(Arc::ptr_eq(&again, &page), "{key:?} was read again");
    }
    assert_eq!(read_since_open(&provider), (3, 3));
}
