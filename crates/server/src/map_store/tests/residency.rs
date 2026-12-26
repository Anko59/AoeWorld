use super::super::{PageResidency, elevation_page_root, persist_prepared};
use super::prepared;
use crate::page_residency::Registry;
use aoe_map::{
    ENVIRONMENT_PAGE_SAMPLES, EnvironmentPageError, EnvironmentPageKey, EnvironmentPageProvider,
    HydrologyEvidenceIndex, HydrologyEvidenceMethod, HydrologyEvidencePage, HydrologyKind,
    HydrologyWaterPolicy, MapPackage, ModernLandCoverPage, PageLayer, WORLD_COVER_OBSERVATION_YEAR,
    ordered_hydrology_page_root, ordered_modern_land_cover_page_root,
};
use std::fs;

#[test]
fn world_bounds_enclose_the_mountain_mesh_and_keep_the_water_floor() {
    use super::super::height_range::HeightRange;
    use aoe_map::{ElevationPage, EnvironmentPage, MapRequest, Ratio, WHOLE_WORLD_SIDE_METERS};

    let mut heights = HeightRange::new();
    let world = MapRequest {
        requested_side_meters: WHOLE_WORLD_SIDE_METERS,
        compression: Ratio::new(1_000, 1).unwrap(),
        ..MapRequest::default()
    };
    assert_eq!(heights.levels(world), None);
    heights.include(&EnvironmentPage::Elevation(ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 1,
        geographic_height_centimeters: vec![-320_000, 699_591],
    }));
    assert_eq!(heights.levels(world), Some((-3, 14)));
    let region = MapRequest {
        requested_side_meters: 300_000,
        ..world
    };
    assert_eq!(heights.levels(region), Some((-3, 6)));
    assert_eq!(world.maximum_surface_level(i16::MAX), i16::MAX);
}

#[test]
fn lazy_residency_matches_dense_chunks_and_fails_closed_for_page_errors() {
    let directory = tempfile::tempdir().expect("package directory");
    let (package, elevation, water, vegetation, land_use) = prepared();
    persist_prepared(
        Some(directory.path()),
        &package,
        &elevation,
        &water,
        &vegetation,
        &land_use,
    )
    .expect("persist");
    let residency = PageResidency::open(directory.path(), &package, &|| false).expect("residency");
    assert_eq!(residency.indexed_pages(), 8);
    assert_eq!(residency.resident_pages(), 0);

    let dense = package
        .generator_with_environment(
            elevation.clone(),
            water.clone(),
            vegetation.clone(),
            land_use.clone(),
        )
        .expect("dense generator")
        .chunk(0, 0)
        .expect("dense chunk");
    let lazy = package
        .generator_with_page_provider(residency.clone())
        .expect("lazy generator")
        .chunk(0, 0)
        .expect("lazy chunk");
    assert_eq!(lazy, dense);
    assert!(lazy.tiles.iter().all(|tile| {
        tile.hydrology_observation.is_none() && tile.modern_land_cover_class.is_none()
    }));
    assert!(residency.resident_pages() <= super::super::residency::MAX_RESIDENT_ENVIRONMENT_PAGES);

    let elevation_key = EnvironmentPageKey {
        layer: PageLayer::Elevation,
        level: 1,
        x: 0,
        y: 0,
    };
    let page_root = elevation_page_root(directory.path(), &package);
    fs::remove_file(page_root.join("1-0-0.json")).expect("remove page");
    // The startup index was valid before the source disappeared. The missing
    // page must fail when its uncached payload is requested.
    let error = residency
        .page(elevation_key, &|| false)
        .expect_err("missing page must fail");
    assert_eq!(error, EnvironmentPageError::Missing);
    assert_eq!(
        residency
            .page(elevation_key, &|| true)
            .expect_err("cancelled page must fail"),
        EnvironmentPageError::Cancelled
    );
}

#[test]
fn lazy_residency_rejects_corruption_after_startup_without_poisoning_other_pages() {
    let directory = tempfile::tempdir().expect("package directory");
    let (package, elevation, water, vegetation, land_use) = prepared();
    persist_prepared(
        Some(directory.path()),
        &package,
        &elevation,
        &water,
        &vegetation,
        &land_use,
    )
    .expect("persist");
    let residency = PageResidency::open(directory.path(), &package, &|| false).expect("residency");
    let elevation_key = EnvironmentPageKey {
        layer: PageLayer::Elevation,
        level: 0,
        x: 0,
        y: 0,
    };
    let water_key = EnvironmentPageKey {
        layer: PageLayer::Water,
        level: 0,
        x: 0,
        y: 0,
    };
    fs::write(
        elevation_page_root(directory.path(), &package).join("0-0-0.json"),
        b"{}",
    )
    .expect("corrupt page");
    assert_eq!(
        residency
            .page(elevation_key, &|| false)
            .expect_err("corrupt page must fail"),
        EnvironmentPageError::Corrupt
    );
    let generator = package
        .generator_with_page_provider(residency.clone())
        .expect("generator");
    assert_eq!(
        generator.chunk(0, 0).expect_err("corrupt corner must fail"),
        EnvironmentPageError::Corrupt
    );
    assert_eq!(
        generator
            .chunk_with_cancel(0, 0, &|| true)
            .expect_err("cancelled chunk must fail"),
        EnvironmentPageError::Cancelled
    );
    assert!(residency.page(water_key, &|| false).is_ok());
}

#[test]
fn provider_registry_bounds_multi_package_residency() {
    let directory = tempfile::tempdir().expect("package directory");
    let (package, elevation, water, vegetation, land_use) = prepared();
    persist_prepared(
        Some(directory.path()),
        &package,
        &elevation,
        &water,
        &vegetation,
        &land_use,
    )
    .expect("persist");
    let provider = PageResidency::open(directory.path(), &package, &|| false).expect("residency");
    let mut registry = Registry::default();
    registry.insert("a".to_owned(), provider.clone());
    registry.insert("b".to_owned(), provider.clone());
    assert_eq!(registry.len(), 2);
    assert!(registry.get("a").is_some());
    registry.insert("c".to_owned(), provider);
    assert!(registry.get("a").is_some());
    assert!(registry.get("b").is_none());
    assert!(registry.get("c").is_some());
}

mod evidence;
