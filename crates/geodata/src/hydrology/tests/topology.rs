use super::*;
use gdal::vector::Geometry;

#[test]
fn endpoint_distance_handles_extreme_projected_coordinates_without_overflow() {
    let reach = RiverReachMetadata {
        next_down_id: 0,
        distance_to_sink_centimeters: 0,
        start_x_centimeters: i32::MAX,
        start_y_centimeters: i32::MAX,
        end_x_centimeters: i32::MAX,
        end_y_centimeters: i32::MIN,
        length_centimeters: 0,
    };
    let delta = i128::from(i32::MAX) - i128::from(i32::MIN);
    assert_eq!(
        endpoint_distance_squared(i32::MIN, i32::MIN, &reach),
        delta * delta
    );
}

fn reach_feature(id: u32, discharge: f64, points: Vec<(f64, f64)>) -> VectorFeature {
    VectorFeature {
        geometry: Geometry::from_wkt("LINESTRING (0 0, 1 1)").expect("geometry"),
        kind: crate::hydrology::HydrologyKind::River,
        river_reach: Some(RiverReachGeometry {
            id,
            next_down_id: 0,
            distance_to_sink_centimeters: 0,
            line_points: points,
            discharge,
        }),
    }
}

#[test]
fn river_index_matches_brute_force_nearest_reach() {
    // Deterministic pseudo-random reaches, plus an exact tie, a below-floor
    // reach, and a widest-corridor diagonal.
    let mut state = 0x1234_5678_u64;
    let mut next = move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((state >> 33) % 10_000) as f64 / 5.0 - 5_000.0
    };
    let mut features = Vec::new();
    for id in 1..=60u32 {
        let points = (0..4).map(|_| (next(), next())).collect::<Vec<_>>();
        let discharge = [0.05, 0.5, 3.0, 40.0, 900.0][id as usize % 5];
        features.push(reach_feature(id, discharge, points));
    }
    features.push(reach_feature(
        7,
        40.0,
        vec![(-100.0, -100.0), (100.0, 100.0)],
    ));
    features.push(reach_feature(
        3,
        40.0,
        vec![(-100.0, -100.0), (100.0, 100.0)],
    ));
    features.push(reach_feature(
        99,
        3600.0,
        vec![(-4_000.0, -4_000.0), (4_000.0, 4_000.0)],
    ));
    let spacing = 250.0;
    let (width, height) = (40usize, 40usize);
    let mut index = RiverIndex::build(&features, -5_000.0, 5_000.0, spacing, width, height);
    for row in 0..80 {
        for column in 0..80 {
            let x = -5_000.0 + (column as f64 + 0.37) * 125.0;
            let y = 5_000.0 - (row as f64 + 0.61) * 125.0;
            let expected = nearest_river_reach(&features, x, y, spacing);
            let actual = index.nearest(x, y, spacing);
            match (expected, actual) {
                (None, None) => {}
                (Some((want, want_station)), Some((got, got_station))) => {
                    assert_eq!(
                        got.river_reach.as_ref().expect("reach").id,
                        want.river_reach.as_ref().expect("reach").id,
                        "cell ({column}, {row})"
                    );
                    assert_eq!(got_station.to_bits(), want_station.to_bits());
                }
                _ => panic!("index disagrees with brute force at ({x}, {y})"),
            }
        }
    }
}
