use super::*;
use crate::gameplay_match::{MatchRules, seats};
use aoe_map::*;
use aoe_simulation::{BuildingKind, GameWorld};
use std::sync::atomic::AtomicUsize;

#[test]
fn minimum_scales_with_land_area() {
    // Two 2x2 islands qualify beside 1024 cells, but not beside 4096.
    for width in [32, 64] {
        let map = LandMasses::from_cells(100, |x, y| {
            x < width && y < width
                || (x == 80 || x == 81) && (y < 2 || (6..8).contains(&y))
                || (x, y) == (90, 90)
        })
        .unwrap();
        assert_eq!(map.count(), 4);
        assert_eq!(map.eligible(TileCoord::new(80, 0)), width == 32);
        assert!(!map.eligible(TileCoord::new(90, 90)));
    }
}

// 32×40 and 16×40 cells, plus two one-cell islands in open sea.
fn continents() -> GameWorld {
    let mut pages = Vec::new();
    let mut field = FieldPyramid::default();
    for (level, width) in [64_u8, 32, 16, 8, 4, 2, 1].into_iter().enumerate() {
        let mut ocean = Vec::new();
        for row in 0..width {
            for col in 0..width {
                let (x, y) = (col * (64 / width), row * (64 / width));
                let land = ((3..35).contains(&x) || (44..60).contains(&x)) && (12..52).contains(&y)
                    || matches!((x, y), (20, 4) | (50, 60));
                ocean.push(if land { 0 } else { 100 });
            }
        }
        let page = WaterPage {
            level: level as u8,
            x: 0,
            y: 0,
            width,
            height: width,
            inland_coverage_percent: vec![0; ocean.len()],
            ocean_coverage_percent: ocean,
        };
        field.levels.push(PyramidLevel {
            samples_per_axis: u16::from(width),
            ordered_page_root: ordered_water_page_root(std::slice::from_ref(&page)).unwrap(),
        });
        pages.push(page);
    }
    let elevation = ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        geographic_height_centimeters: vec![0],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 1,
        geographic_millimeters_per_sample: 61_440_000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: vec![PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: ordered_page_root(std::slice::from_ref(&elevation)).unwrap(),
            }],
        },
        water: Some(field),
        ..Default::default()
    };
    let request = MapRequest {
        requested_side_meters: 61_440,
        compression: Ratio::new(30, 1).unwrap(),
        ..Default::default()
    };
    let package = MapPackage::with_prepared_environment(
        MAP_GENERATOR_VERSION,
        request,
        vec![],
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .unwrap();
    GameWorld::from_prepared_map(package, vec![elevation], pages, vec![], vec![]).unwrap()
}

#[test]
fn seats_follow_area_avoid_shores_and_repeat_across_workers() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut world = continents();
                world.set_limits(MatchRules::default().limits(30));
                let mut centers = Vec::new();
                seats::place_villages(
                    &mut world,
                    30,
                    Some(2164),
                    &AtomicUsize::new(0),
                    &|| false,
                    &mut |_, _, center| {
                        centers.push(center);
                        Ok(())
                    },
                )
                .unwrap();
                let mut counts = [0; 2];
                let mut coastal = 0;
                for b in world
                    .buildings()
                    .filter(|b| b.kind == BuildingKind::TownCenter)
                {
                    let x = b.footprint.min.x + 2;
                    let y = b.footprint.min.y + 2;
                    assert_eq!(centers[usize::from(b.player.0)], TileCoord::new(x, y));
                    let (index, left, right) = if x < 40 * 16 {
                        (0, 3 * 16, 35 * 16)
                    } else {
                        (1, 44 * 16, 60 * 16)
                    };
                    let depth = (x - left).min(right - x).min(y - 12 * 16).min(52 * 16 - y);
                    assert!(depth >= 0, "off continent at {x},{y}");
                    coastal += usize::from(depth <= 12);
                    counts[index] += 1;
                }
                assert_eq!(counts, [20, 10]);
                assert!(coastal <= 3, "{coastal} coastal starts");
                (centers, world.canonical_hash_hex())
            })
    };
    let single = run(1);
    assert_eq!(single, run(4));
    assert_eq!(
        single.1,
        "133f4457b05059792f5ca4479cfa86e4c8c39128fb1a2fa3b8974281213acdb8"
    );
}
