use super::*;

pub(crate) fn overview_response(covered: bool) -> MapPackage {
    use aoe_map::*;
    let request = MapRequest::default();
    let field = |mut axis| {
        let mut levels = Vec::new();
        loop {
            levels.push(PyramidLevel {
                samples_per_axis: axis,
                ordered_page_root: [3; 32],
            });
            if axis == 1 {
                break;
            }
            axis = axis.div_ceil(2);
        }
        FieldPyramid { levels }
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 1024,
        geographic_millimeters_per_sample: 1000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: field(1024),
        water: Some(field(1024)),
        vegetation: Some(field(1024)),
        historical_land_use: Some(field(1024)),
        hydrology_evidence: covered.then(|| HydrologyEvidenceIndex {
            samples_per_axis: 1024,
            page_samples: ENVIRONMENT_PAGE_SAMPLES,
            world_cover_year: WORLD_COVER_OBSERVATION_YEAR,
            policy: HydrologyWaterPolicy::HistoricalOverviewWithMappedNaturalWaterV1,
            hydrology_page_root: [4; 32],
            modern_land_cover_page_root: [5; 32],
            water_model: Some(HydrologyWaterModelIndex {
                model_version: HYDROLOGY_WATER_MODEL_VERSION,
                samples_per_axis: 1024,
                target_year_ce: 600,
                correction_document: WaterCorrectionDocument::empty(request, 1024).unwrap(),
            }),
        }),
    };
    let mut sources = (0..7)
        .map(|i| SourceLock {
            id: format!("fixture-{i}"),
            provider: "fixture".into(),
            release: "current".into(),
            url: "https://example.invalid/source".into(),
            sha256: [1; 32],
            acquired_at: "fixture".into(),
            native_resolution: "fixture".into(),
            crs: "EPSG:4326".into(),
            vertical_datum: "fixture".into(),
            license: "fixture".into(),
            preprocessing_version: "fixture".into(),
        })
        .collect::<Vec<_>>();
    if covered {
        for id in ["hydrolakes-v1.0-global-gdb", "hydrorivers-v1.0-eu-shp"] {
            let mut lock = sources[0].clone();
            lock.id = id.into();
            lock.preprocessing_version = format!(
                "modern-landcover=not-requested;modern-class=0-nodata;2021=classification-legend-only;{RIVER_DENSITY_PREPROCESSING}"
            );
            sources.push(lock);
        }
    }
    let package = MapPackage::with_prepared_environment(
        aoe_map::MAP_GENERATOR_VERSION,
        request,
        sources,
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .unwrap();
    if covered {
        package
    } else {
        package
            .with_preparation_note(PreparationNote::OutsideRiverCoverage)
            .unwrap()
    }
}
