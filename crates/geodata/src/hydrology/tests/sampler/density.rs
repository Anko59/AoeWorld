use super::*;

#[test]
fn the_global_mask_counts_physical_area_instead_of_projected_area() {
    let request = MapRequest {
        requested_side_meters: aoe_map::WHOLE_WORLD_SIDE_METERS,
        ..MapRequest::default()
    };
    let all = land_area_km2(request, request.requested_side_meters, 4, &[0; 16]);
    let half = land_area_km2(request, request.requested_side_meters, 4, &[50; 16]);
    // Whole-world maps cover the band from 60°S to 90°N (equal-area), whose
    // physical area is the Earth's 510,066,000 km² times (1 + sin 60°) / 2.
    let band = 510_066_000.0 * MapRequest::WORLD_SINE_SPAN / 2.0;
    assert!((all - band).abs() < 1000.0);
    assert!((all - 475_900_000.0).abs() < 100_000.0);
    assert!((half - all / 2.0).abs() < 1e-6);
}

#[test]
fn a_regional_mask_respects_fractional_ocean_coverage() {
    let request = MapRequest::default();
    let area = land_area_km2(request, 1000, 2, &[0, 50, 50, 100]);
    assert!((area - 0.5).abs() < 1e-6);
}
