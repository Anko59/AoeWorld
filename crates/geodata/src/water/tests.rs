use super::window::{Box4, MAX_EDGE_DEGREES, clip_ring, densify};
use super::*;
use gdal::{DriverManager, spatial_ref::SpatialRef, vector::LayerOptions};
use std::{
    io::Write,
    sync::atomic::{AtomicU64, Ordering},
};
use zip::{ZipWriter, write::SimpleFileOptions};

/// Reaches from Alaska to Argentina and holds the antipode of `inland_china`.
const AMERICAS: &str = "POLYGON ((-168 66, -130 70, -60 50, -35 -5, -60 -55, -75 -50, \
     -82 0, -105 20, -130 55, -168 55, -168 66))";
const ASIA: &str = "POLYGON ((90 15, 125 15, 125 50, 90 50, 90 15))";

fn inland_china() -> MapRequest {
    MapRequest {
        center_latitude_e7: 318_800_000,
        center_longitude_e7: 1_113_200_000,
        requested_side_meters: 6_021_000,
        ..MapRequest::default()
    }
}

fn holds(window: &[Box4], longitude: f64, latitude: f64) -> bool {
    window.iter().any(|[west, south, east, north]| {
        (*west..=*east).contains(&longitude) && (*south..=*north).contains(&latitude)
    })
}

#[test]
fn a_far_polygon_round_the_antipode_does_not_cover_the_sea() {
    let (root, archive) = vector_archive(&[AMERICAS, ASIA]);
    let prepared = prepare_ocean_coverage(&archive, inland_china(), 32, vec![0; 32 * 32])
        .expect("prepared coastline");
    let ocean = &prepared.pages[0].ocean_coverage_percent;
    let at = |x: usize, y: usize| ocean[y * 32 + x];
    assert_eq!(at(16, 16), 0, "the Asian polygon is land");
    assert_eq!(at(31, 16), 100, "east of the Asian polygon is ocean");
    assert_eq!(at(0, 16), 100, "west of the Asian polygon is ocean");
    fs::remove_dir_all(root).expect("remove vector fixture");
}

#[test]
fn land_window_wraps_the_antimeridian_and_excludes_the_antipode() {
    let mekong = MapRequest {
        center_latitude_e7: 145_000_000,
        center_longitude_e7: 1_048_000_000,
        requested_side_meters: 960_000,
        ..MapRequest::default()
    };
    let window = geographic_window(mekong, 960_000);
    let envelope = |west, south, east, north| gdal::vector::Envelope {
        MinX: west,
        MaxX: east,
        MinY: south,
        MaxY: north,
    };
    // Peru holds the Mekong antipode (14.5 S, 75.2 W); Indochina is kept.
    assert!(!near_footprint(
        &window,
        &envelope(-81.0, -18.0, -68.0, 0.0)
    ));
    assert!(near_footprint(&window, &envelope(-10.0, 1.0, 180.0, 77.0)));
    let fiji = MapRequest {
        center_latitude_e7: -170_000_000,
        center_longitude_e7: 1_790_000_000,
        ..mekong
    };
    let window = geographic_window(fiji, 960_000);
    assert_eq!(window.len(), 2);
    assert!(near_footprint(
        &window,
        &envelope(-179.9, -17.0, -179.0, -16.0)
    ));
    let pole = MapRequest {
        center_latitude_e7: 880_000_000,
        ..mekong
    };
    let window = geographic_window(pole, 960_000);
    assert_eq!(window.len(), 1);
    assert_eq!(
        [window[0][0], window[0][2], window[0][3]],
        [-180.0, 180.0, 90.0]
    );
}

#[test]
fn box_width_is_the_extent_of_the_cap() {
    let window = geographic_window(inland_china(), 6_021_000);
    assert_eq!(window.len(), 1);
    let [west, _, east, _] = window[0];
    assert!((62.0..64.0).contains(&west), "west {west}");
    assert!((159.0..161.0).contains(&east), "east {east}");
}

#[test]
fn a_box_round_a_pole_leaves_out_the_antipode() {
    let request = MapRequest {
        center_latitude_e7: 300_000_000,
        center_longitude_e7: 100_000_000,
        requested_side_meters: 10_000_000,
        ..MapRequest::default()
    };
    let window = geographic_window(request, 10_000_000);
    assert!(!holds(&window, -170.0, -30.0));
    assert!(holds(&window, 10.0, 30.0));
    assert!(holds(&window, -170.0, 30.0));
    assert!(holds(&window, -150.0, -30.0));
}

#[test]
fn clipping_keeps_only_the_box_and_densifies_its_edges() {
    let square = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [0.0, 10.0],
        [0.0, 0.0],
    ];
    let clipped = clip_ring(&square, [5.0, -5.0, 20.0, 5.0]);
    assert_eq!(clipped.len(), 4);
    assert!(
        clipped
            .iter()
            .all(|[x, y]| (5.0..=10.0).contains(x) && (0.0..=5.0).contains(y))
    );
    assert!(clip_ring(&square, [20.0, 20.0, 30.0, 30.0]).is_empty());
    let dense = densify(&clipped);
    for (index, [x, y]) in dense.iter().enumerate() {
        let [next_x, next_y] = dense[(index + 1) % dense.len()];
        assert!((next_x - x).abs().max((next_y - y).abs()) <= MAX_EDGE_DEGREES);
    }
}

#[test]
fn dry_sea_floor_is_refused_and_real_depressions_are_not() {
    let water = |ocean: u8| PreparedWater {
        field: FieldPyramid { levels: Vec::new() },
        pages: vec![WaterPage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            ocean_coverage_percent: vec![ocean, 0, 0, 0],
            inland_coverage_percent: vec![0; 4],
        }],
    };
    let ground = |centimeters: i32| {
        [ElevationPage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            geographic_height_centimeters: vec![centimeters; 4],
        }]
    };
    assert!(water(0).with_sea_checked(&ground(-400_000)).is_err());
    assert!(water(100).with_sea_checked(&ground(-400_000)).is_ok());
    // The Dead Sea shore.
    assert!(water(0).with_sea_checked(&ground(-43_000)).is_ok());
}

#[test]
fn coastline_supersampling_preserves_partial_ocean_coverage() {
    let land = [
        0, 0, 100, 100, 0, 0, 100, 100, 0, 0, 100, 100, 0, 0, 100, 100,
    ];
    assert_eq!(
        ocean_coverage(2, 4, &land).expect("coverage"),
        [100, 0, 100, 0]
    );
    assert!(ocean_coverage(2, 4, &land[..15]).is_err());
}

#[test]
fn native_vector_zip_is_rasterized_and_pyramided() {
    let (root, archive) =
        vector_archive(&["POLYGON ((2.0 48.0, 2.35 48.0, 2.35 50.0, 2.0 50.0, 2.0 48.0))"]);
    let prepared = prepare_ocean_coverage(&archive, MapRequest::default(), 2, vec![60; 4])
        .expect("prepared coastline");
    assert_eq!(prepared.field.levels.len(), 2);
    assert_eq!(prepared.pages.len(), 2);
    let page = &prepared.pages[0];
    assert!(page.ocean_coverage_percent.contains(&0));
    assert!(page.ocean_coverage_percent.contains(&100));
    assert!(page.inland_coverage_percent.contains(&60));
    assert!(
        page.ocean_coverage_percent
            .iter()
            .zip(&page.inland_coverage_percent)
            .any(|(ocean, inland)| *ocean == 0 && *inland == 60)
    );
    fs::remove_dir_all(root).expect("remove vector fixture");
}

/// A zipped GeoJSON land layer, as `(temporary directory, archive)`.
fn vector_archive(polygons: &[&str]) -> (PathBuf, PathBuf) {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("aoe-water-test-{}-{serial}", std::process::id()));
    fs::create_dir_all(&root).expect("temporary directory");
    let geojson = root.join("land.geojson");
    let driver = DriverManager::get_driver_by_name("GeoJSON").expect("GeoJSON driver");
    let mut dataset = driver
        .create_vector_only(&geojson)
        .expect("GeoJSON dataset");
    let wgs84 = SpatialRef::from_epsg(4326).expect("WGS84");
    {
        let mut layer = dataset
            .create_layer(LayerOptions {
                name: "land",
                srs: Some(&wgs84),
                ty: gdal::vector::OGRwkbGeometryType::wkbPolygon,
                ..Default::default()
            })
            .expect("land layer");
        for polygon in polygons {
            layer
                .create_feature(gdal::vector::Geometry::from_wkt(polygon).expect("land polygon"))
                .expect("land feature");
        }
    }
    dataset.flush_cache().expect("flush GeoJSON");
    drop(dataset);

    let archive = root.join("land.zip");
    let mut zip = ZipWriter::new(fs::File::create(&archive).expect("vector archive"));
    zip.start_file("land.geojson", SimpleFileOptions::default())
        .expect("vector member");
    zip.write_all(&fs::read(&geojson).expect("GeoJSON bytes"))
        .expect("vector bytes");
    zip.finish().expect("finish vector archive");
    (root, archive)
}
