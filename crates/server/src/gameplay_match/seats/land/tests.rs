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
    islands(1024, 64, |x, y| {
        let (x, y) = (x / 16, y / 16);
        ((3..35).contains(&x) || (44..60).contains(&x)) && (12..52).contains(&y)
            || matches!((x, y), (20, 4) | (50, 60))
    })
}

fn islands(side: i32, samples: u16, land: impl Fn(i32, i32) -> bool) -> GameWorld {
    let mut pages = Vec::new();
    let mut field = FieldPyramid::default();
    let mut width = samples;
    loop {
        let first = pages.len();
        for y in 0..width.div_ceil(64) {
            for x in 0..width.div_ceil(64) {
                let size = width.min(64);
                let mut ocean = Vec::new();
                let tile = |i: u16| i32::from(i) * side / i32::from(width);
                for row in 0..size {
                    for col in 0..size {
                        ocean.push(if land(tile(x * 64 + col), tile(y * 64 + row)) {
                            0
                        } else {
                            100
                        });
                    }
                }
                pages.push(WaterPage {
                    level: field.levels.len() as u8,
                    x,
                    y,
                    width: size as u8,
                    height: size as u8,
                    inland_coverage_percent: vec![0; ocean.len()],
                    ocean_coverage_percent: ocean,
                });
            }
        }
        field.levels.push(PyramidLevel {
            samples_per_axis: width,
            ordered_page_root: ordered_water_page_root(&pages[first..]).unwrap(),
        });
        if width == 1 {
            break;
        }
        width = width.div_ceil(2);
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
        geographic_millimeters_per_sample: side as u64 * 60_000,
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
        requested_side_meters: side as u64 * 60,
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
                assert_eq!(world.counters()["start_landmasses"], 2);
                assert!(coastal <= 3, "{coastal} coastal starts");
                (centers, world.canonical_hash_hex())
            })
    };
    let single = run(1);
    assert_eq!(single, run(4));
    assert_eq!(
        single.1,
        "20aca2f8b1b1511470dd0a8f5a9775c1150cda6467002a27ca9506d69088f64c"
    );
}

#[test]
fn every_eligible_continent_gets_a_start_before_area_sharing() {
    for (large, small, seats) in [(30, 10, 4), (200, 12, 100), (320, 20, 100)] {
        let map = LandMasses::from_cells(large + small + 1, |x, y| {
            (x < large && y < large) || (x > large && y < small)
        })
        .unwrap();
        let starts = ideals(&map, &map.regions(), large + small + 1, seats, None).unwrap();
        assert_eq!(starts.len(), seats);
        assert_eq!(starts.iter().filter(|p| p.x > large).count(), 1);
    }
}

#[test]
fn offshore_anchors_keep_the_single_continent_ring() {
    let map = LandMasses::from_cells(1024, |x, _| x < 736).unwrap();
    let ring = seats::match_ideals(1024, 4, None);
    assert_eq!(ring.iter().filter(|p| p.x == 758).count(), 2);
    assert_eq!(ideals(&map, &map.regions(), 1024, 4, None).unwrap(), ring);
}

type Rect = (i32, i32, i32, i32);

fn reserved(side: i32, seed: u64, rects: &[Rect], blocked: fn(TileCoord) -> bool) {
    let region = |x, y| {
        rects
            .iter()
            .position(|&(l, r, t, b)| (l..r).contains(&x) && (t..b).contains(&y))
    };
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                // Two-tile water cells keep straight shores through terrain generation.
                let mut world = islands(side, (side / 2) as u16, |x, y| region(x, y).is_some());
                world.set_limits(MatchRules::default().limits(rects.len()));
                let mut starts = Vec::new();
                seats::place_villages_observed(
                    &mut world,
                    rects.len(),
                    Some(seed),
                    &AtomicUsize::new(0),
                    &|| false,
                    &mut |_, _, center| {
                        // Reject obstructed sites before the simulation populates them.
                        if blocked(center) {
                            return Err(aoe_simulation::EconomyError::InvalidFootprint.into());
                        }
                        Ok(())
                    },
                    &mut |_, ideal, center, _| starts.push((ideal, center)),
                )
                .unwrap();
                for (ideal, center) in &starts {
                    assert_eq!(
                        region(ideal.x, ideal.y),
                        region(center.x, center.y),
                        "{starts:?}"
                    );
                }
                assert_eq!(world.counters()["start_landmasses"], rects.len() as u64);
                (starts, world.canonical_hash_hex())
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn relocation_keeps_the_blocked_western_continent() {
    reserved(1024, 35, &[(96, 176, 96, 496), (184, 600, 96, 496)], |p| {
        p.x < 176 && p.y <= 250
    });
}

#[test]
fn separation_cannot_evict_a_small_island() {
    reserved(
        3072,
        223,
        &[(400, 1040, 400, 1040), (272, 368, 480, 576)],
        |_| false,
    );
}

#[test]
fn close_islands_keep_both_reservations_beside_a_mainland() {
    reserved(
        4096,
        204,
        &[
            (512, 736, 512, 640),
            (768, 992, 512, 640),
            (512, 1536, 1024, 2048),
        ],
        |_| false,
    );
}
