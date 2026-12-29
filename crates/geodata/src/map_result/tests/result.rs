use super::*;

fn package() -> MapPackage {
    MapPackage::with_prepared_environment(
        MAP_GENERATOR_VERSION,
        MapRequest::default(),
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        PreparedEnvironment::default(),
    )
    .expect("package")
}

fn generated() -> GeneratedMap {
    GeneratedMap {
        package: package(),
        elevation_pages: Vec::new(),
        water_pages: Vec::new(),
        vegetation_pages: Vec::new(),
        historical_land_use_pages: Vec::new(),
        hydrology_evidence_pages: Vec::new(),
        modern_land_cover_pages: Vec::new(),
    }
}

#[test]
fn complete_prepared_result_validates_without_provider_or_filesystem_access() {
    generated().validate().expect("complete empty prepared map");
}
