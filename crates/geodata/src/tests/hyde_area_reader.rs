use super::*;

#[test]
fn dateline_cells_are_unwrapped_around_the_request_center_and_conserved() {
    let polygon = vec![
        HydeGeographicPoint {
            longitude_degrees: 179.9,
            latitude_degrees: -0.1,
        },
        HydeGeographicPoint {
            longitude_degrees: -179.9,
            latitude_degrees: -0.1,
        },
        HydeGeographicPoint {
            longitude_degrees: -179.9,
            latitude_degrees: 0.1,
        },
        HydeGeographicPoint {
            longitude_degrees: 179.9,
            latitude_degrees: 0.1,
        },
    ];
    let source = HydeSourceAreaCell {
        polygon: polygon.clone(),
        state: HydeAreaState::Land,
        crop_area_square_kilometers: Some(0.0),
        grazing_area_square_kilometers: Some(0.0),
        population: Some(0.0),
        valid_land_area_square_kilometers: None,
    };
    let allocations = allocate_hyde_area_window(
        &[source],
        &[HydeTargetAreaCell { polygon }],
        -178_000_000,
        1_798_000_000,
    )
    .expect("dateline cells are local in the request-centered projection");

    assert!(allocations[0].land_area_square_meters > 0.0);
    assert!(allocations[0].outside_area_square_meters < 1.0e-4);
}
