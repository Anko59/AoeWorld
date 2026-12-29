use super::*;

#[path = "tests/strict.rs"]
mod strict;

fn environment() -> PreparedEnvironment {
    PreparedEnvironment {
        samples_per_axis: 4,
        geographic_millimeters_per_sample: 30_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: crate::FieldPyramid {
            levels: vec![
                crate::PyramidLevel {
                    samples_per_axis: 4,
                    ordered_page_root: [1; 32],
                },
                crate::PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: [2; 32],
                },
                crate::PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: [3; 32],
                },
            ],
        },
        water: None,
        vegetation: None,
        historical_land_use: None,
        hydrology_evidence: None,
    }
}
fn source(id: &str) -> SourceLock {
    SourceLock {
        id: id.to_owned(),
        provider: "fixture".to_owned(),
        release: "test".to_owned(),
        url: "https://example.invalid/test".to_owned(),
        sha256: [7; 32],
        acquired_at: "2026-09-18T00:00:00Z".to_owned(),
        native_resolution: "30 meters".to_owned(),
        crs: "EPSG:4326".to_owned(),
        vertical_datum: "EGM2008".to_owned(),
        license: "test-only".to_owned(),
        preprocessing_version: "test-v1".to_owned(),
    }
}

#[test]
fn validation_rejects_tampering_and_other_generation_recipe_identity() {
    let mut package = MapPackage::new(1, MapRequest::default(), vec![]).expect("package");
    package.estimate.tiles_per_side += 1;
    assert_eq!(package.validate(), Err(MapPackageError::NonCanonicalFields));
    let current = MapPackage::new(1, MapRequest::default(), vec![]).expect("package");
    package = current.clone();
    package.content_hash = hash_package(
        package.generator_version,
        package.request,
        &package.source_locks,
        &package.projection,
        &package.provenance,
        &package.environment,
        HashMode::Content(crate::GENERATION_RECIPE_VERSION + 1),
    );
    assert_eq!(package.validate(), Err(MapPackageError::NonCanonicalFields));
    assert_eq!(
        package.generator().chunk(0, 0),
        current.generator().chunk(0, 0)
    );
    package = current.clone();
    package.generation_recipe_version += 1;
    assert_eq!(
        package.validate(),
        Err(MapPackageError::InvalidGenerationRecipeVersion)
    );
}

#[test]
fn unsupported_schemas_and_vector_access_without_typed_pages_are_rejected() {
    let mut environment = environment();
    environment.hydrology_evidence = Some(crate::HydrologyEvidenceIndex {
        samples_per_axis: 2,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        world_cover_year: crate::WORLD_COVER_OBSERVATION_YEAR,
        policy: crate::HydrologyWaterPolicy::HistoricalOverviewWithMappedNaturalWaterV1,
        hydrology_page_root: [4; 32],
        modern_land_cover_page_root: [5; 32],
        water_model: None,
    });
    let package = MapPackage::with_prepared_environment(
        crate::MAP_GENERATOR_VERSION,
        MapRequest::default(),
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .expect("typed-evidence package");
    assert!(matches!(
        package.generator_with_elevation(Vec::new()),
        Err(MapPackageError::InvalidEnvironment)
    ));
    assert!(matches!(
        package.generator_with_environment(Vec::new(), Vec::new(), Vec::new(), Vec::new()),
        Err(MapPackageError::InvalidEnvironment)
    ));
    for schema_version in [0, crate::MAP_SCHEMA_VERSION + 1] {
        let mut unsupported_schema = package.clone();
        unsupported_schema.schema_version = schema_version;
        assert_eq!(
            unsupported_schema.validate(),
            Err(MapPackageError::NonCanonicalFields)
        );
    }
}
