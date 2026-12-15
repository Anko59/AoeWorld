use super::*;

#[test]
fn world_footprint_covers_every_longitude_and_stops_at_sixty_south() {
    let request = MapRequest {
        requested_side_meters: aoe_map::WHOLE_WORLD_SIDE_METERS,
        compression: aoe_map::Ratio::new(240, 1).unwrap(),
        ..MapRequest::default()
    };
    let points = projected_footprint(request, 1).unwrap();
    assert_eq!(
        points,
        [
            GeographicPoint {
                longitude_e7: -1_800_000_000,
                latitude_e7: 900_000_000
            },
            GeographicPoint {
                longitude_e7: 1_800_000_000,
                latitude_e7: 900_000_000
            },
            GeographicPoint {
                longitude_e7: 1_800_000_000,
                latitude_e7: -600_000_000
            },
            GeographicPoint {
                longitude_e7: -1_800_000_000,
                latitude_e7: -600_000_000
            },
            GeographicPoint {
                longitude_e7: -1_800_000_000,
                latitude_e7: 900_000_000
            },
        ]
    );
    let side = request.estimate().unwrap().effective_side_meters as f64;
    let definition = crate::request_projection(request).unwrap();
    let (longitude, latitude) = inverse_project(&definition, side * 0.499, side * 0.499).unwrap();
    assert!((longitude - 179.64).abs() < 0.000001);
    assert!((latitude - MapRequest::world_latitude(0.001).to_degrees()).abs() < 0.000001);
    let distortion = projection_distortion(request).unwrap();
    assert!(distortion.min_scale_error_ppm < 0);
    assert!(distortion.max_scale_error_ppm > 0);
}

#[test]
fn a_larger_world_square_covers_the_same_earth() {
    let preset = MapRequest {
        requested_side_meters: aoe_map::WHOLE_WORLD_SIDE_METERS,
        compression: aoe_map::Ratio::new(240, 1).unwrap(),
        ..MapRequest::default()
    };
    let larger = MapRequest {
        requested_side_meters: 24_000_000,
        ..preset
    };
    assert_eq!(
        projected_footprint(larger, 4).unwrap(),
        projected_footprint(preset, 4).unwrap()
    );
    let side = larger.estimate().unwrap().effective_side_meters as f64;
    let definition = crate::request_projection(larger).unwrap();
    let (longitude, latitude) = inverse_project(&definition, side / 4.0, -side / 4.0).unwrap();
    assert!((longitude - 90.0).abs() < 0.000001);
    assert!((latitude - MapRequest::world_latitude(0.75).to_degrees()).abs() < 0.000001);
}
