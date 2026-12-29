use super::*;
use aoe_map::{
    ENVIRONMENT_PAGE_SAMPLES, ElevationPage, EnvironmentalProvenance, FieldPyramid,
    LayerProvenance, MapRequest, PreparedEnvironment, ProjectionMetadata, PyramidLevel, Ratio,
    ordered_page_root,
};

use std::fs;

fn source_lock() -> aoe_map::SourceLock {
    aoe_map::SourceLock {
        id: "synthetic-reference".to_owned(),
        provider: "test-only".to_owned(),
        release: "fixture".to_owned(),
        url: "https://example.invalid/synthetic-reference".to_owned(),
        sha256: [5; 32],
        acquired_at: "2026-09-26T00:00:00Z".to_owned(),
        native_resolution: "fixture".to_owned(),
        crs: "EPSG:4326".to_owned(),
        vertical_datum: "fixture".to_owned(),
        license: "test-only".to_owned(),
        preprocessing_version: "fixture-v1".to_owned(),
    }
}

fn synthetic_reference_package(center: (i32, i32)) -> (MapPackage, ElevationPage) {
    let request = MapRequest {
        center_latitude_e7: center.0,
        center_longitude_e7: center.1,
        requested_side_meters: 100_000,
        compression: Ratio::new(1, 1).expect("1:1 fixture compression"),
        ..MapRequest::default()
    };
    let elevation = ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        geographic_height_centimeters: vec![0],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 1,
        geographic_millimeters_per_sample: 1_000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: vec![PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: ordered_page_root(std::slice::from_ref(&elevation))
                    .expect("synthetic elevation root"),
            }],
        },
        ..PreparedEnvironment::default()
    };
    let package = MapPackage::with_prepared_environment(
        aoe_map::MAP_GENERATOR_VERSION,
        request,
        vec![source_lock()],
        ProjectionMetadata::default(),
        EnvironmentalProvenance {
            elevation: LayerProvenance::SourceDerived,
            ..EnvironmentalProvenance::default()
        },
        environment,
    )
    .expect("small synthetic reference package");
    (package, elevation)
}

fn persist_synthetic_reference(directory: &Path, package: &MapPackage, page: &ElevationPage) {
    fs::create_dir_all(directory).expect("synthetic package directory");
    let hash = package.content_hash_hex();
    let pages = directory.join("pages").join(&hash).join("elevation");
    fs::create_dir_all(&pages).expect("synthetic source page directory");
    fs::write(
        directory.join(format!("{hash}.json")),
        serde_json::to_vec(package).expect("synthetic manifest"),
    )
    .expect("write synthetic manifest");
    fs::write(
        pages.join("0-0-0.json"),
        serde_json::to_vec(page).expect("synthetic source page"),
    )
    .expect("write synthetic source page");
    super::super::tests::persist_synthetic_atlas(directory, package);
}

#[test]
fn reference_loader_checks_the_persisted_package_and_fixed_location_without_claiming_source_data() {
    let directory = tempfile::tempdir().expect("synthetic reference directory");
    let center = (250_000_000, -50_000_000);
    let (package, page) = synthetic_reference_package(center);
    let hash = package.content_hash_hex();
    persist_synthetic_reference(directory.path(), &package, &page);
    assert_eq!(
        load_reference_package(directory.path(), &hash)
            .expect("synthetic fixture meets the manifest contract")
            .content_hash_hex(),
        hash
    );
    assert!(matches!(
        load_reference_package(directory.path(), &"0".repeat(64)),
        Err(SourceQualificationError::UnknownPackage { .. })
    ));

    let wrong_directory = tempfile::tempdir().expect("wrong-center fixture directory");
    let (wrong_center, page) = synthetic_reference_package((250_000_000, -49_999_999));
    let wrong_hash = wrong_center.content_hash_hex();
    persist_synthetic_reference(wrong_directory.path(), &wrong_center, &page);
    assert!(matches!(
        load_reference_package(wrong_directory.path(), &wrong_hash),
        Err(SourceQualificationError::GeographicReferenceLocationMismatch { .. })
    ));
}
