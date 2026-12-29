use super::*;

fn point(longitude: f64, latitude: f64) -> HydeGeographicPoint {
    HydeGeographicPoint {
        longitude_degrees: longitude,
        latitude_degrees: latitude,
    }
}

fn rectangle(west: f64, south: f64, east: f64, north: f64) -> Vec<HydeGeographicPoint> {
    vec![
        point(west, south),
        point(east, south),
        point(east, north),
        point(west, north),
    ]
}

fn source(
    polygon: Vec<HydeGeographicPoint>,
    state: HydeAreaState,
    crop: Option<f64>,
    grazing: Option<f64>,
    population: Option<f64>,
) -> HydeSourceAreaCell {
    HydeSourceAreaCell {
        polygon,
        state,
        crop_area_square_kilometers: crop,
        grazing_area_square_kilometers: grazing,
        population,
        valid_land_area_square_kilometers: None,
    }
}

fn target(polygon: Vec<HydeGeographicPoint>) -> HydeTargetAreaCell {
    HydeTargetAreaCell { polygon }
}

fn land_source(
    polygon: Vec<HydeGeographicPoint>,
    crop: f64,
    grazing: f64,
    population: f64,
) -> HydeSourceAreaCell {
    source(
        polygon,
        HydeAreaState::Land,
        Some(crop),
        Some(grazing),
        Some(population),
    )
}

fn projected_area_square_kilometers(polygon: &[HydeGeographicPoint]) -> f64 {
    project_polygon(
        polygon,
        &equal_area_transform(0, 0).expect("local equal-area transform"),
    )
    .expect("projected polygon")
    .area
        / 1_000_000.0
}

#[test]
fn target_page_enumeration_order_does_not_change_page_allocations() {
    let source_cell = source(
        rectangle(-0.2, -0.1, 0.4, 0.1),
        HydeAreaState::Land,
        Some(36.0),
        Some(6.0),
        Some(720.0),
    );
    let pages = vec![
        vec![
            target(rectangle(-0.2, -0.1, 0.0, 0.1)),
            target(rectangle(0.0, -0.1, 0.2, 0.1)),
        ],
        vec![target(rectangle(0.2, -0.1, 0.4, 0.1))],
    ];
    let forward = pages
        .iter()
        .map(|targets| {
            allocate_hyde_area_window(std::slice::from_ref(&source_cell), targets, 0, 0)
                .expect("allocated forward page")
        })
        .collect::<Vec<_>>();
    let mut reversed_pages = pages;
    reversed_pages.reverse();
    let mut reversed = reversed_pages
        .iter()
        .map(|targets| {
            let mut sources = vec![source_cell.clone()];
            sources.reverse();
            allocate_hyde_area_window(&sources, targets, 0, 0).expect("allocated reversed page")
        })
        .collect::<Vec<_>>();
    reversed.reverse();

    assert_eq!(forward, reversed);
}

#[test]
fn source_land_quantities_above_area_or_combined_capacity_are_rejected() {
    let polygon = rectangle(-0.2, -0.1, 0.2, 0.1);
    let land_area = projected_area_square_kilometers(&polygon);
    let half = land_area / 2.0;
    let cases = [
        (land_area + 1.0, 0.0, "land area"),
        (0.0, land_area + 1.0, "land area"),
        (half, half + 1.0, "capacity"),
    ];

    for (crop, grazing, expected_reason) in cases {
        let result = allocate_hyde_area_window(
            &[land_source(polygon.clone(), crop, grazing, 0.0)],
            &[target(polygon.clone())],
            0,
            0,
        );
        assert!(
            matches!(
                result,
                Err(GeodataError::Preparation(reason)) if reason.contains(expected_reason)
            ),
            "expected rejection containing {expected_reason:?}"
        );
    }
}

#[path = "hyde_area_valid.rs"]
mod valid_land_tests;
