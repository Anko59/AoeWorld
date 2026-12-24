use super::*;
use aoe_map::{
    ElevationPage, EnvironmentPage, EnvironmentPageError, EnvironmentPageKey,
    EnvironmentPageProvider, EnvironmentalProvenance, FieldPyramid, HydrologyEvidenceIndex,
    HydrologyEvidenceMethod, HydrologyEvidencePage, HydrologyKind, HydrologyWaterModelIndex,
    HydrologyWaterModelPage, HydrologyWaterPolicy, MapRequest, ModernLandCoverPage, PageLayer,
    PreparedEnvironment, ProjectionMetadata, PyramidLevel, WORLD_COVER_OBSERVATION_YEAR,
    WaterFlowDirection, WaterModelProvenance, ordered_hydrology_page_root,
    ordered_modern_land_cover_page_root, ordered_page_root,
};
use axum::http::StatusCode;
use std::{collections::BTreeMap, sync::Arc};

mod bounds;
mod ground;
mod landscape;
mod minimap;
mod minimap_waiting;
mod preview;
mod stored;

#[tokio::test]
async fn inline_preparation_keeps_its_slot_until_cancelled_work_stops() {
    use std::time::{Duration, Instant};
    use tokio::sync::oneshot;

    let directory = tempfile::tempdir().expect("package directory");
    let state = stored::started(directory.path());
    let (started, wait_started) = oneshot::channel();
    let (observed, wait_observed) = oneshot::channel();
    let (finish, wait_finish) = std::sync::mpsc::channel();
    let running = tokio::spawn({
        let state = state.clone();
        async move {
            prepare_inline_package::<()>(&state, move |cancelled| {
                started.send(()).expect("caller waits for work to start");
                let deadline = Instant::now() + Duration::from_secs(2);
                while !cancelled() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(1));
                }
                observed
                    .send(cancelled())
                    .expect("caller waits for cancellation");
                let _ = wait_finish.recv_timeout(Duration::from_secs(2));
                Err("test work ended".to_owned())
            })
            .await
        }
    });
    wait_started.await.expect("work started");
    let check_busy = || async {
        let result =
            prepare_inline_package::<()>(&state, |_| panic!("work admitted while busy")).await;
        assert_eq!(
            result.expect_err("work is still busy").0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    };
    check_busy().await;
    running.abort();
    assert!(running.await.expect_err("caller cancelled").is_cancelled());
    assert!(wait_observed.await.expect("worker reached cancellation"));
    check_busy().await;
    finish.send(()).expect("worker is waiting to stop");
    tokio::time::timeout(Duration::from_secs(2), async {
        while state.inline_map_preparation.available_permits() == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("worker released admission");
}

#[derive(Debug, Default)]
struct MemoryPageProvider {
    pages: BTreeMap<EnvironmentPageKey, Arc<EnvironmentPage>>,
}

impl EnvironmentPageProvider for MemoryPageProvider {
    fn page(
        &self,
        key: EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        self.pages
            .get(&key)
            .cloned()
            .ok_or(EnvironmentPageError::Missing)
    }
}

pub(super) fn elevation_overview() -> ElevationPage {
    ElevationPage {
        level: 1,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        geographic_height_centimeters: vec![12_345],
    }
}

fn modeled_source_package() -> (
    MapPackage,
    MemoryPageProvider,
    ElevationPage,
    HydrologyEvidencePage,
    ModernLandCoverPage,
) {
    let request = MapRequest {
        requested_side_meters: 256,
        compression: aoe_map::Ratio::new(1, 1).expect("compression"),
        ..MapRequest::default()
    };
    let elevation = ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        geographic_height_centimeters: vec![-90_000, 250_000, 12_345, -100],
    };
    let water_model = HydrologyWaterModelPage {
        kind: vec![HydrologyKind::Lake as u8; 4],
        surface_level_centimeters: vec![Some(450_000); 4],
        flow_direction: vec![WaterFlowDirection::Unknown as u8; 4],
        provenance: vec![WaterModelProvenance::ModelledLakeSurface as u8; 4],
    };
    let hydrology = HydrologyEvidencePage {
        river_segments: Vec::new(),
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        kind: vec![HydrologyKind::Lake as u8; 4],
        method: vec![HydrologyEvidenceMethod::HydroLakesExtent as u8; 4],
        water_model: Some(water_model),
    };
    let land_cover = ModernLandCoverPage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        worldcover_class: vec![40; 4],
    };
    let document = aoe_map::WaterCorrectionDocument::empty(request, 2).expect("correction doc");
    let mut provider = MemoryPageProvider::default();
    provider.pages.insert(
        EnvironmentPageKey {
            layer: PageLayer::Elevation,
            level: 0,
            x: 0,
            y: 0,
        },
        Arc::new(EnvironmentPage::Elevation(elevation.clone())),
    );
    provider.pages.insert(
        EnvironmentPageKey {
            layer: PageLayer::HydrologyEvidence,
            level: 0,
            x: 0,
            y: 0,
        },
        Arc::new(EnvironmentPage::HydrologyEvidence(hydrology.clone())),
    );
    let environment = PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 1_000,
        page_samples: 64,
        // The canonical pyramid ends at one sample; its overview lies within
        // the level-zero height range.
        elevation: FieldPyramid {
            levels: vec![
                PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: ordered_page_root(std::slice::from_ref(&elevation))
                        .expect("elevation root"),
                },
                PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: ordered_page_root(&[elevation_overview()])
                        .expect("overview root"),
                },
            ],
        },
        water: None,
        vegetation: None,
        historical_land_use: None,
        hydrology_evidence: Some(HydrologyEvidenceIndex {
            samples_per_axis: 2,
            page_samples: 64,
            world_cover_year: WORLD_COVER_OBSERVATION_YEAR,
            policy: HydrologyWaterPolicy::HistoricalOverviewWithMappedNaturalWaterV1,
            hydrology_page_root: ordered_hydrology_page_root(std::slice::from_ref(&hydrology))
                .expect("hydrology root"),
            modern_land_cover_page_root: ordered_modern_land_cover_page_root(std::slice::from_ref(
                &land_cover,
            ))
            .expect("land-cover root"),
            water_model: Some(HydrologyWaterModelIndex {
                model_version: aoe_map::HYDROLOGY_WATER_MODEL_VERSION,
                samples_per_axis: 2,
                target_year_ce: 600,
                correction_document: document,
            }),
        }),
    };
    let package = MapPackage::with_prepared_environment(
        MAP_GENERATOR_VERSION,
        request,
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .expect("prepared source package");
    (package, provider, elevation, hydrology, land_cover)
}

#[tokio::test]
async fn source_height_bounds_include_all_elevation_and_modeled_water_samples() {
    let directory = tempfile::tempdir().expect("package directory");
    let (package, pages) = stored::modeled(MAP_GENERATOR_VERSION);
    stored::publish(directory.path(), &package, &pages);
    let state = stored::started(directory.path());
    assert_eq!(
        stored::served_bounds(&state, &package).await,
        Ok((-900, 4_500))
    );
}

#[tokio::test]
async fn fallback_height_bounds_cover_the_procedural_relief_range() {
    let directory = tempfile::tempdir().expect("package directory");
    let package = MapPackage::new(MAP_GENERATOR_VERSION, MapRequest::default(), Vec::new())
        .expect("fallback package");
    stored::publish(directory.path(), &package, &[]);
    let state = stored::started(directory.path());
    assert_eq!(
        stored::served_bounds(&state, &package).await,
        Ok((-502, 502))
    );
    assert_eq!(state.page_residencies.write().await.len(), 0);
}

#[test]
fn fallback_preview_is_bounded_and_does_not_require_activation() {
    let package = MapPackage::new(MAP_GENERATOR_VERSION, MapRequest::default(), Vec::new())
        .expect("fallback package");
    let preview = preview_package(package, None, &|| false).expect("fallback preview");
    assert_eq!(preview.samples_per_axis, PREVIEW_SAMPLES_PER_AXIS);
    assert_eq!(
        preview.cells.len(),
        usize::from(PREVIEW_SAMPLES_PER_AXIS).pow(2)
    );
    assert!(!preview.source_backed);
    assert!(preview.minimum_height_centimeters <= preview.maximum_height_centimeters);
}

#[test]
fn preview_coordinate_rejects_arithmetic_and_i32_overflow() {
    assert_eq!(preview_coordinate(0, 0).expect("zero map"), 0);
    assert!(preview_coordinate(u64::MAX, u16::MAX).is_err());
    assert!(preview_coordinate(i32::MAX as u64 * 2, 15).is_err());
}

mod rivers;

#[tokio::test]
async fn content_roster_reset_builds_the_coastal_fixture() {
    let config = crate::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        scenario: aoe_scenario::SMOKE,
        tick_hz: 20,
        asset_pack: None,
        map_package_directory: None,
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: ".cache/geodata".into(),
    };
    let state = crate::AppState::new(&config, "roster-reset-test").unwrap();
    assert_eq!(
        reset(
            State(state),
            Query::try_from_uri(&"/maps/reset?scenario=content-roster".parse().unwrap()).unwrap(),
        )
        .await,
        StatusCode::NO_CONTENT
    );
}
