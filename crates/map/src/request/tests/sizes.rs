use super::*;

#[test]
fn preserves_large_regional_requests_and_their_centre() {
    let request = MapRequest {
        requested_side_meters: 12_500_000,
        compression: Ratio::new(40, 1).unwrap(),
        ..MapRequest::default()
    };
    assert_eq!(request.normalized().unwrap(), request);
    assert!(!request.is_whole_world());
    assert_eq!(request.estimate().unwrap().tiles_per_side, 156_250);
}

#[test]
fn rejects_a_size_that_cannot_fit_with_any_supported_compression() {
    let request = MapRequest {
        requested_side_meters: u64::MAX,
        ..MapRequest::default()
    };
    assert_eq!(request.compatible_compression(), None);
    assert!(matches!(
        request.estimate(),
        Err(MapRequestError::NoCompatibleCompression { .. })
    ));
}

#[test]
fn whole_world_is_canonical_and_preserves_the_tile_limit() {
    let request = MapRequest {
        requested_side_meters: WHOLE_WORLD_SIDE_METERS,
        compression: Ratio::new(240, 1).unwrap(),
        ..MapRequest::default()
    };
    let normalized = request.normalized().unwrap();
    assert!(normalized.is_whole_world());
    assert_eq!(
        (
            normalized.center_latitude_e7,
            normalized.center_longitude_e7
        ),
        (0, 0)
    );
    assert_eq!(normalized.estimate().unwrap().tiles_per_side, 41_667);
    assert!(
        MapRequest {
            compression: Ratio::new(30, 1).unwrap(),
            ..request
        }
        .estimate()
        .is_err()
    );
}

#[test]
fn a_larger_whole_world_request_keeps_its_nominal_side_and_global_projection() {
    let request = MapRequest {
        requested_side_meters: 24_000_000,
        compression: Ratio::new(240, 1).unwrap(),
        ..MapRequest::default()
    };
    let normalized = request.normalized().unwrap();
    assert!(normalized.is_whole_world());
    assert_eq!(normalized.requested_side_meters, 24_000_000);
    assert_eq!(normalized.center_latitude_e7, 0);
    assert_eq!(normalized.center_longitude_e7, 0);
    assert_eq!(normalized.estimate().unwrap().tiles_per_side, 50_000);
}
