use super::super::minimap::{
    FLAT_SHADE, MAX_BACKGROUND_MINIMAPS, MINIMAP_HEADER_BYTES, MINIMAP_MAGIC, MinimapCache,
    MinimapClass, MinimapError, classify, finish, minimap_raster, minimap_tile,
};
use super::MemoryPageProvider;
use aoe_core::TileCoord;
use aoe_map::{
    ElevationPage, EnvironmentPage, EnvironmentalProvenance, FieldPyramid, MAP_GENERATOR_VERSION,
    MapChunkGenerator, MapPackage, MapRequest, PotentialBiomePage, PreparedEnvironment,
    ProjectionMetadata, PyramidLevel, Ratio, WaterPage,
};
use axum::http::StatusCode;
use std::sync::Arc;

fn pyramid() -> FieldPyramid {
    FieldPyramid {
        levels: [4, 2, 1]
            .into_iter()
            .map(|samples_per_axis| PyramidLevel {
                samples_per_axis,
                ordered_page_root: [7; 32],
            })
            .collect(),
    }
}

/// A 4×4 source grid: an ocean column in the west, level forest country with
/// one lake in the middle, and a mountain column in the east.
fn coast_forest_mountain() -> (MapPackage, MapChunkGenerator) {
    let request = MapRequest {
        requested_side_meters: 15_360,
        ..MapRequest::default()
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 4,
        geographic_millimeters_per_sample: 3_840_000,
        page_samples: 64,
        elevation: pyramid(),
        water: Some(pyramid()),
        vegetation: Some(pyramid()),
        historical_land_use: None,
        hydrology_evidence: None,
    };
    let package = MapPackage::with_prepared_environment(
        MAP_GENERATOR_VERSION,
        request,
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .expect("synthetic source package");
    let row = |values: [i32; 4]| (0..4).flat_map(move |_| values).collect::<Vec<_>>();
    let mut inland = vec![0_u8; 16];
    inland[2 * 4 + 1] = 100;
    let pages = [
        EnvironmentPage::Elevation(ElevationPage {
            level: 0,
            x: 0,
            y: 0,
            width: 4,
            height: 4,
            geographic_height_centimeters: row([-5_000, 20_000, 20_000, 300_000]),
        }),
        EnvironmentPage::Water(WaterPage {
            level: 0,
            x: 0,
            y: 0,
            width: 4,
            height: 4,
            ocean_coverage_percent: row([100, 0, 0, 0]).into_iter().map(|v| v as u8).collect(),
            inland_coverage_percent: inland,
        }),
        EnvironmentPage::Vegetation(PotentialBiomePage {
            level: 0,
            x: 0,
            y: 0,
            width: 4,
            height: 4,
            potential_biome_class: vec![14; 16],
        }),
    ];
    let mut provider = MemoryPageProvider::default();
    for page in pages {
        provider.pages.insert(page.key(), Arc::new(page));
    }
    let generator = package
        .generator_with_page_provider(Arc::new(provider))
        .expect("provider generator");
    (package, generator)
}

fn count(raster: &[u8], class: MinimapClass) -> usize {
    raster[MINIMAP_HEADER_BYTES..]
        .iter()
        .filter(|cell| *cell & 0x0f == class as u8)
        .count()
}

#[path = "minimap_rivers.rs"]
mod rivers;

#[path = "minimap_sources.rs"]
mod sources;

#[path = "minimap_reference.rs"]
mod reference;

fn slow_task(
    release: &Arc<std::sync::atomic::AtomicBool>,
    raster: u8,
) -> tokio::task::JoinHandle<Result<Vec<u8>, MinimapError>> {
    let release = release.clone();
    tokio::task::spawn_blocking(move || {
        while !release.load(std::sync::atomic::Ordering::Acquire) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Ok(vec![raster])
    })
}

#[tokio::test]
async fn a_raster_past_its_deadline_is_cached_for_the_retry_with_bounded_background_work() {
    let minimaps = Arc::new(tokio::sync::Mutex::new(MinimapCache::default()));
    let release = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let budget = std::time::Duration::from_millis(20);
    for index in 0..=MAX_BACKGROUND_MINIMAPS {
        let mut cache = minimaps.lock().await;
        let result = finish(
            &mut cache,
            &minimaps,
            index.to_string(),
            budget,
            slow_task(&release, index as u8),
            (),
        )
        .await;
        assert_eq!(
            result.expect_err("past deadline"),
            StatusCode::SERVICE_UNAVAILABLE
        );
        // The same hash is never computed twice at once.
        assert_eq!(
            cache.pending.contains(&index.to_string()),
            index < MAX_BACKGROUND_MINIMAPS
        );
    }
    assert_eq!(minimaps.lock().await.pending.len(), MAX_BACKGROUND_MINIMAPS);
    release.store(true, std::sync::atomic::Ordering::Release);
    for _ in 0..200 {
        if minimaps.lock().await.pending.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let mut cache = minimaps.lock().await;
    assert!(cache.pending.is_empty());
    assert_eq!(cache.get("0").as_deref(), Some(&[0_u8][..]));
    assert_eq!(cache.get("1").as_deref(), Some(&[1_u8][..]));
    assert!(
        cache.get("2").is_none(),
        "the over-limit raster was not kept"
    );
}
