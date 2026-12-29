use super::*;

#[test]
fn whole_world_historical_area_conserves_quantities_across_grid_edges() {
    let polygon = |west, east, south, north| {
        [(west, north), (east, north), (east, south), (west, south)]
            .map(
                |(longitude_degrees, latitude_degrees)| HydeGeographicPoint {
                    longitude_degrees,
                    latitude_degrees,
                },
            )
            .to_vec()
    };
    let source = HydeSourceAreaCell {
        polygon: polygon(-180.0, -179.0, 89.0, 90.0),
        state: HydeAreaState::Land,
        crop_area_square_kilometers: Some(12.0),
        grazing_area_square_kilometers: Some(9.0),
        population: Some(90.0),
        valid_land_area_square_kilometers: Some(30.0),
    };
    let targets = [(89.6, 90.0), (89.0, 89.6)]
        .into_iter()
        .flat_map(|(south, north)| {
            [(-180.0, -179.4), (-179.4, -179.0)]
                .into_iter()
                .map(move |(west, east)| HydeTargetAreaCell {
                    polygon: polygon(west, east, south, north),
                })
        })
        .collect::<Vec<_>>();
    let allocations = allocate_rectangular(&[source], &targets, 2).unwrap();
    assert!(
        allocations
            .iter()
            .all(|cell| cell.outside_area_square_meters == 0.0)
    );
    let crop: f64 = allocations
        .iter()
        .map(|cell| cell.crop_area_square_kilometers)
        .sum();
    let population: f64 = allocations.iter().map(|cell| cell.population).sum();
    assert!((crop - 12.0).abs() < 1.0e-9);
    assert!((population - 90.0).abs() < 1.0e-9);
}
