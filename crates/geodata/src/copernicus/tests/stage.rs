use super::*;
use aoe_map::{FieldPyramid, PageLayer, PyramidLevel};
use std::sync::atomic::AtomicBool;

fn prepared_package(samples_per_axis: u16) -> MapPackage {
    let levels = if samples_per_axis == 2 {
        vec![
            PyramidLevel {
                samples_per_axis: 2,
                ordered_page_root: [1; 32],
            },
            PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: [2; 32],
            },
        ]
    } else {
        vec![PyramidLevel {
            samples_per_axis,
            ordered_page_root: [3; 32],
        }]
    };
    let environment = PreparedEnvironment {
        samples_per_axis,
        geographic_millimeters_per_sample: 1_000,
        page_samples: aoe_map::ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid { levels },
        water: None,
        vegetation: None,
        historical_land_use: None,
        hydrology_evidence: None,
    };
    MapPackage::with_prepared_environment(
        MAP_GENERATOR_VERSION,
        MapRequest::default(),
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .expect("prepared package")
}

#[test]
fn cancelled_tile_acquisition_stops_before_provider_access() {
    let root =
        std::env::temp_dir().join(format!("aoe-copernicus-cancelled-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cache = SourceCache::new(root.clone(), DownloadPolicy::default()).expect("cache");
    let bounds = Bounds {
        min_latitude: 48,
        max_latitude: 48,
        min_longitude: 2,
        max_longitude: 2,
    };
    let cancelled = AtomicBool::new(true);
    assert!(matches!(
        acquire_tiles(&cache, bounds, DemResolution::Glo90, &cancelled),
        Err(GeodataError::Cache(crate::CacheError::Cancelled))
    ));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn staged_publish_validates_axis_and_missing_layers_before_writing_manifest() {
    let root = std::env::temp_dir().join(format!(
        "aoe-copernicus-stage-publish-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("stage root");
    let output = root.join("output");
    let package = prepared_package(2);
    let stage = Stage::new(&root).expect("stage");

    assert!(matches!(
        publish_staged_pages(&stage, &output, &package, 3),
        Err(GeodataError::Preparation(
            "staged package axis does not match its manifest"
        ))
    ));

    stage
        .write(PageLayer::Elevation, 0, 0, 0, b"level-zero")
        .expect("level zero page");
    stage
        .write(PageLayer::Elevation, 1, 0, 0, b"overview")
        .expect("overview page");
    assert!(matches!(
        publish_staged_pages(&stage, &output, &package, 2),
        Err(GeodataError::Preparation("detailed water field is missing"))
    ));
    assert!(
        !output
            .join(format!("{}.json", package.content_hash_hex()))
            .exists()
    );
    drop(stage);
    let _ = std::fs::remove_dir_all(root);
}
