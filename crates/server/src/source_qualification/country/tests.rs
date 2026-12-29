use super::*;

#[test]
fn procedural_package_cannot_be_country_source_evidence() {
    let request = aoe_map::MapRequest {
        requested_side_meters: 1_200_000,
        compression: aoe_map::Ratio::new(30, 1).expect("compression"),
        ..aoe_map::MapRequest::default()
    };
    let package = MapPackage::new(aoe_map::GENERATION_RECIPE_VERSION, request, Vec::new())
        .expect("procedural package");
    assert!(!supported_country(&package));
}
