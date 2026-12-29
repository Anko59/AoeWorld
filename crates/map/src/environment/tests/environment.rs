use super::*;

#[test]
fn prepared_field_requires_a_complete_bounded_pyramid() {
    let field = PreparedEnvironment {
        samples_per_axis: 4,
        geographic_millimeters_per_sample: 30_000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: vec![
                PyramidLevel {
                    samples_per_axis: 4,
                    ordered_page_root: [1; 32],
                },
                PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: [2; 32],
                },
                PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: [3; 32],
                },
            ],
        },
        water: None,
        vegetation: None,
        historical_land_use: None,

        hydrology_evidence: None,
    };
    assert!(field.validate().is_ok());
    let mut invalid = field;
    invalid.elevation.levels[1].samples_per_axis = 3;
    assert_eq!(invalid.validate(), Err(EnvironmentError::InvalidPyramid));
}

#[test]
fn complete_prepared_pages_override_fallback_relief_and_apply_compression() {
    let first = ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        geographic_height_centimeters: vec![-100, 200, 300, 400],
    };
    let second = ElevationPage {
        level: 1,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        geographic_height_centimeters: vec![250],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 125_000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: vec![
                PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: ordered_page_root(std::slice::from_ref(&first))
                        .expect("root"),
                },
                PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: ordered_page_root(std::slice::from_ref(&second))
                        .expect("root"),
                },
            ],
        },
        water: None,
        vegetation: None,
        historical_land_use: None,

        hydrology_evidence: None,
    };
    let request = crate::MapRequest {
        requested_side_meters: 250,
        compression: crate::Ratio::new(1, 1).expect("compression"),
        ..crate::MapRequest::default()
    };
    let package = crate::MapPackage::with_prepared_environment(
        1,
        request,
        Vec::new(),
        crate::ProjectionMetadata::default(),
        crate::EnvironmentalProvenance::default(),
        environment,
    )
    .expect("package");
    let terrain = package
        .generator_with_elevation(vec![first, second])
        .expect("prepared terrain");
    let low_elevation = terrain
        .tile_at(aoe_core::TileCoord::new(0, 0))
        .expect("low elevation");
    assert_eq!(low_elevation.geographic_height_centimeters, -100);
    assert_eq!(
        low_elevation.elevation_provenance,
        crate::Provenance::SourceDerived
    );
    assert_eq!(low_elevation.water_provenance, crate::Provenance::Fallback);
    let tile = terrain
        .tile_at(aoe_core::TileCoord::new(124, 124))
        .expect("tile");
    assert_eq!(tile.geographic_height_centimeters, 400);
    assert_eq!(tile.game_height_level, 4);
    assert_eq!(tile.elevation_provenance, crate::Provenance::SourceDerived);
}
