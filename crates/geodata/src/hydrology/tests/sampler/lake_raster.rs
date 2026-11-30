use super::*;
use crate::hydrology::MAX_PAGE_FEATURES;

#[test]
fn large_regional_page_samples_lakes_across_the_feature_budget() {
    let driver = DriverManager::get_driver_by_name("Memory").unwrap();
    let mut lakes = driver.create_vector_only("dense-lakes").unwrap();
    let reference = SpatialRef::from_epsg(4326).unwrap();
    {
        let layer = lakes
            .create_layer(LayerOptions {
                name: "lakes",
                srs: Some(&reference),
                ty: OGRwkbGeometryType::wkbPolygon,
                ..Default::default()
            })
            .unwrap();
        layer
            .create_defn_fields(&[("Lake_type", OGRFieldType::OFTInteger)])
            .unwrap();
        let add_lake = |wkt: &str, kind| {
            let mut feature = Feature::new(layer.defn()).unwrap();
            feature.set_field_integer(0, kind).unwrap();
            feature
                .set_geometry(Geometry::from_wkt(wkt).unwrap())
                .unwrap();
            feature.create(&layer).unwrap();
        };
        // A sub-sample lake centered on the sample at row 31, column 32.
        let center = polygon_wkt((7_800.0, 7_800.0, 8_200.0, 8_200.0));
        add_lake(&center, 1);
        for index in 0..MAX_PAGE_FEATURES {
            let west = 0.5 + (index % 100) as f64 * 0.01;
            let south = 47.0 + (index / 100) as f64 * 0.01;
            let east = west + 0.004;
            let north = south + 0.004;
            add_lake(
                &format!(
                    "POLYGON (({west} {south}, {east} {south}, {east} {north}, {west} {north}, {west} {south}))"
                ),
                1,
            );
        }
        add_lake(&center, 2);
        add_lake(&polygon_wkt((22_000.0, 6_000.0, 26_000.0, 10_000.0)), 3);
    }

    let length = usize::from(PAGE).pow(2);
    let mut sampler = Sampler {
        request: MapRequest {
            requested_side_meters: 1_024_000,
            ..request()
        },
        axis: PAGE,
        tiles: Vec::new(),
        ocean: vec![0; length],
        lakes,
        rivers: Vec::new(),
        river_reaches: Default::default(),
        river_cells: vec![None; length],
        river_topology: None,
        reopen: None,
    };
    let (pages, _) = sampler.pages().unwrap();
    assert_eq!(pages.len(), 1);
    let row = 31 * usize::from(PAGE);
    assert_eq!(pages[0].kind[row + 32], HydrologyKind::Lake as u8);
    assert_eq!(pages[0].kind[row + 33], HydrologyKind::RegulatedLake as u8);
}

#[test]
fn irregular_polygon_samples_keep_notch_and_island() {
    use super::super::super::hydrology_sampling::VectorFeature;
    let geometry = Geometry::from_wkt("POLYGON ((1 1, 31 1, 31 31, 20 31, 20 23, 14 23, 14 31, 1 31, 1 1), (7 7, 7 12, 12 12, 12 7, 7 7))").unwrap();
    let expected = geometry.clone();
    let samples = super::super::lakes::rasterize_lakes(
        vec![VectorFeature {
            geometry,
            kind: HydrologyKind::Lake,
            river_reach: None,
        }],
        32,
        32,
        0.0,
        32.0,
        1.0,
    )
    .unwrap();
    for y in 0..32 {
        for x in 0..32 {
            let point =
                Geometry::from_wkt(&format!("POINT ({} {})", x as f64 + 0.5, 31.5 - y as f64))
                    .unwrap();
            assert_eq!(
                samples[y * 32 + x].is_some(),
                expected.contains(&point),
                "sample {x},{y}"
            );
        }
    }
    for (x, y) in [(16, 4), (9, 22)] {
        for dy in -1..=1 {
            for dx in -1..=1 {
                assert!(samples[((y + dy) * 32 + x + dx) as usize].is_none());
            }
        }
    }
}
