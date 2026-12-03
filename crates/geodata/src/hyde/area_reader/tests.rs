use super::*;

#[test]
fn whole_world_historical_page_covers_the_pole_and_dateline_edge() {
    let request = MapRequest {
        center_latitude_e7: 0,
        center_longitude_e7: 0,
        requested_side_meters: aoe_map::WHOLE_WORLD_SIDE_METERS,
        compression: aoe_map::Ratio::new(240, 1).unwrap(),
        ..MapRequest::default()
    };
    let side = request.estimate().unwrap().effective_side_meters;
    let transform = target_to_wgs84(request).unwrap();
    let (targets, _) = target_page(
        &transform,
        side,
        1024,
        PageBounds {
            x: 1023,
            y: 0,
            width: 1,
            height: 1,
        },
        request,
    )
    .unwrap();
    let mut polygon = targets[0].polygon.clone();
    for north in &mut polygon[..2] {
        north.latitude_degrees = 90.0;
    }
    assert_eq!(polygon[1].longitude_degrees, 180.0);
    let sources = vec![HydeSourceAreaCell {
        polygon,
        state: HydeAreaState::Ocean,
        crop_area_square_kilometers: None,
        grazing_area_square_kilometers: None,
        population: None,
        valid_land_area_square_kilometers: None,
    }];
    let allocations = allocate_page(request, &sources, &targets, 1).unwrap();
    assert!(allocations[0].ocean_area_square_meters > 0.0);
    assert_eq!(allocations[0].outside_area_square_meters, 0.0);
}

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

#[test]
fn split_allocation_subpages_reassemble_original_row_major_page() {
    let page = PageBounds {
        x: 11,
        y: 7,
        width: 5,
        height: 3,
    };
    let children = split_page_bounds(page).expect("nontrivial page splits");
    let mut output = vec![usize::MAX; page_cell_count(page)];

    for child in children {
        let values = (0..child.height)
            .flat_map(|row| {
                (0..child.width).map(move |column| {
                    usize::from(child.y + row) * 1_000 + usize::from(child.x + column)
                })
            })
            .collect::<Vec<_>>();
        place_child_values(page, child, &values, &mut output);
    }

    for row in 0..page.height {
        for column in 0..page.width {
            let index = usize::from(row) * usize::from(page.width) + usize::from(column);
            assert_eq!(
                output[index],
                usize::from(page.y + row) * 1_000 + usize::from(page.x + column)
            );
        }
    }
}
