use super::*;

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
    assert!(matches!(
        MapRequest {
            requested_side_meters: WHOLE_WORLD_SIDE_METERS + 1,
            ..request
        }
        .estimate(),
        Err(MapRequestError::InvalidSide)
    ));
}
