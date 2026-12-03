use super::*;

#[test]
fn the_global_mask_counts_physical_area_instead_of_projected_area() {
    let request = MapRequest {
        requested_side_meters: aoe_map::WHOLE_WORLD_SIDE_METERS,
        ..MapRequest::default()
    };
    let all: f64 = page_land_areas(request, request.requested_side_meters, 4, &[0; 16])
        .iter()
        .sum();
    let half: f64 = page_land_areas(request, request.requested_side_meters, 4, &[50; 16])
        .iter()
        .sum();
    assert!((all - 510_066_000.0).abs() < 1000.0);
    assert!((half - all / 2.0).abs() < 1e-6);
}

#[test]
fn a_regional_mask_respects_fractional_ocean_coverage() {
    let request = MapRequest::default();
    let area: f64 = page_land_areas(request, 1000, 2, &[0, 50, 50, 100])
        .iter()
        .sum();
    assert!((area - 0.5).abs() < 1e-6);
}

#[test]
fn the_reach_quota_scales_with_land_area_instead_of_the_number_of_pages() {
    for land in [200_000.0, 2_000_000.0, 20_000_000.0] {
        let pages = [land / 4.0, 0.0, land / 2.0, land / 4.0];
        let limits = page_reach_limits(&pages);
        let density = limits.iter().sum::<usize>() as f64 * 1000.0 / land;
        assert_eq!(limits[1], 0);
        assert!((density - 10.0).abs() < 0.05);
    }
    assert_eq!(page_reach_limits(&[0.0, 0.0]), [0, 0]);
}
