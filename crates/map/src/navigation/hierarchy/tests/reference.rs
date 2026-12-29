//! Differential reachability: the reference walks tiles and knows no portals.
use super::super::*;
use crate::RouteTerrain;
use std::collections::{BTreeSet, VecDeque};

fn reachable(
    generator: &MapChunkGenerator,
    overlay: &ResourceOverlay,
    origin: TileCoord,
) -> BTreeSet<TileCoord> {
    let open = |tile| generator.route_walkable(overlay, tile, &|| false).unwrap();
    let edge = |from, to| generator.route_edge_clear(from, to, &|| false).unwrap();
    let mut seen = BTreeSet::from([origin]);
    let mut queue = VecDeque::from([origin]);
    while let Some(from) = queue.pop_front() {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let to = TileCoord::new(from.x + dx, from.y + dy);
                if (dx == 0 && dy == 0) || seen.contains(&to) || !open(to) || !edge(from, to) {
                    continue;
                }
                if dx != 0 && dy != 0 {
                    let (a, b) = (TileCoord::new(to.x, from.y), TileCoord::new(from.x, to.y));
                    if !open(a) || !open(b) || !edge(from, a) || !edge(from, b) {
                        continue;
                    }
                }
                seen.insert(to);
                queue.push_back(to);
            }
        }
    }
    seen
}

pub(in crate::navigation::hierarchy) fn cliff_fixture(
    plateau: impl Fn(i32, i32) -> bool,
) -> MapChunkGenerator {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    use static_data::WalkRun;
    let generator = flat_terrain_with_water_wall(96, -1, -1);
    let mut chunks = Vec::new();
    for y in 0..3 {
        for x in 0..3 {
            let mut chunk = generator
                .prepare_static_navigation_chunk(x, y, &|| false)
                .unwrap();
            let run = |end, height| WalkRun {
                end,
                height,
                flags: 7,
            };
            // From the step at (31,31) both corners are legal. From the
            // height-2 plateau both corners drop two levels and are illegal.
            chunk.runs = if x == 0 && y == 0 {
                Box::new([run(1023, 0), run(1024, 1)])
            } else {
                Box::new([run(1024, if plateau(x, y) { 2 } else { 0 })])
            };
            chunks.push(chunk);
        }
    }
    generator.install_static_navigation(chunks).unwrap();
    // The edits above replaced the heights after the flat graph was
    // computed. Rebuild every entrance from the edited walk cells, including
    // chunks whose edges do not see the obstacle in the central chunk.
    let mut rebuilt = Vec::new();
    for y in 0..3 {
        for x in 0..3 {
            rebuilt.push(
                generator
                    .prepare_static_navigation_chunk(x, y, &|| false)
                    .unwrap(),
            );
        }
    }
    let terrain = flat_terrain_with_water_wall(96, -1, -1);
    terrain.install_static_navigation(rebuilt).unwrap();
    terrain
}

#[test]
fn provisional_ray_cannot_trap_an_order_on_a_one_way_plateau() {
    use crate::{RoutePlanner, RoutePlannerPoll};
    let generator = cliff_fixture(|x, y| x == 1 && y == 1);
    let answers = crate::PortalAnswers::default();
    let terrain = Army(&generator, &answers, 100);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(48, 52, 1, 1))
        .unwrap();
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let mut at = TileCoord::new(4, 4);
    let goal = TileCoord::new(90, 90);
    let mut planner = RoutePlanner::new(at, goal, crate::MAX_ROUTE_PLANNER_WORK);
    for _ in 0..64 {
        match planner.poll(&terrain, &overlay, 1024, &|| false) {
            RoutePlannerPoll::Path(path) => {
                assert_eq!(path.tiles[0], at);
                for tile in path.tiles {
                    assert!(!(32..64).contains(&tile.x) || !(32..64).contains(&tile.y));
                    at = tile;
                }
            }
            RoutePlannerPoll::Complete => {
                assert_eq!(at, goal);
                return;
            }
            other => panic!("unexpected march outcome {other:?}"),
        }
    }
    panic!("failed to reach {goal:?} from the low ground");
}

struct Army<'a>(&'a MapChunkGenerator, &'a crate::PortalAnswers, u64);

impl RouteTerrain for Army<'_> {
    fn march_graph(&self) -> Option<(&crate::PortalAnswers, u64, &MapChunkGenerator)> {
        Some((self.1, self.2, self.0))
    }

    fn route_walkable(
        &self,
        overlay: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool> {
        self.0.route_walkable(overlay, tile, cancelled)
    }

    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool> {
        self.0.route_edge_clear(from, to, cancelled)
    }

    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32> {
        self.0.route_step_cost(from, to, cancelled)
    }
}

#[test]
fn closed_ground_checks_only_the_unissued_march_including_its_corners() {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    use crate::{RoutePlanner, RoutePlannerPoll};
    let generator = flat_terrain_with_water_wall(64, 32, 46);
    let answers = crate::PortalAnswers::default();
    let terrain = Army(&generator, &answers, 100);
    let overlay = ResourceOverlay::default();
    for (from, to) in [(2, 58), (58, 2)] {
        let mut planner = RoutePlanner::new(
            TileCoord::new(5, from),
            TileCoord::new(5, to),
            crate::MAX_ROUTE_PLANNER_WORK,
        );
        assert!(matches!(
            planner.poll(&terrain, &overlay, 8192, &|| false),
            RoutePlannerPoll::Path(_)
        ));
        for ahead in [false, true] {
            if ahead {
                planner.plan_ahead(&terrain, &overlay, 8192, &|| false);
            }
            // Read the paid steps without granting a single new one.
            let mut copy = planner.clone();
            let RoutePlannerPoll::Path(tail) = copy.poll(&terrain, &overlay, 0, &|| false) else {
                panic!("expected an unissued segment")
            };
            let bounds = planner.planned_steps_area().unwrap();
            for y in 0..64 {
                for x in 2..9 {
                    let area = aoe_core::TileRect::from_xywh(x, y, 2, 1);
                    let padded = aoe_core::TileRect::from_xywh(x - 1, y - 1, 4, 3);
                    let near =
                        bounds.contains(area.min) || bounds.contains(TileCoord::new(x + 1, y));
                    assert_eq!(
                        near && planner.touches(area),
                        tail.tiles.iter().any(|&at| padded.contains(at)),
                        "{from} to {to}, ahead {ahead}, {area:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn shared_corridor_reaches_the_gap_from_either_start_and_follows_closures() {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    use crate::{RoutePlanner, RoutePlannerPoll};
    let generator = flat_terrain_with_water_wall(64, 32, 46);
    let answers = crate::PortalAnswers::default();
    let terrain = Army(&generator, &answers, 100);
    let goal = TileCoord::new(54, 4);
    let walk = |overlay: &ResourceOverlay, start: TileCoord, expected: TileCoord| {
        let mut planner = RoutePlanner::new(start, goal, crate::MAX_ROUTE_PLANNER_WORK);
        let mut at = start;
        for _ in 0..200 {
            match planner.poll(&terrain, overlay, 64, &|| false) {
                RoutePlannerPoll::Path(path) => {
                    assert_eq!(path.tiles[0], at);
                    for &tile in path.tiles.iter().skip(1) {
                        let offset = (tile.x - at.x, tile.y - at.y);
                        assert!(
                            crate::route_neighbor_clear(&terrain, overlay, at, offset, &|| false)
                                .unwrap()
                        );
                        at = tile;
                    }
                }
                RoutePlannerPoll::Complete | RoutePlannerPoll::Unreachable => {
                    assert_eq!(at, expected);
                    return;
                }
                other => panic!("unexpected march outcome {other:?}"),
            }
        }
        panic!("no terminal answer");
    };
    let mut overlay = ResourceOverlay::default();
    walk(&overlay, TileCoord::new(10, 4), goal);
    walk(&overlay, TileCoord::new(3, 5), goal);
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(32, 46, 1, 1))
        .unwrap();
    walk(&overlay, TileCoord::new(10, 4), TileCoord::new(31, 4));
}

#[test]
fn prepared_nearest_points_match_a_full_tile_flood_on_seeded_landscapes() {
    for seed in 0..8_u64 {
        let generator = MapChunkGenerator::new([seed as u8; 32], seed, 64);
        let overlay = ResourceOverlay::default();
        generator.prepare_navigation(&overlay, &|| false).unwrap();
        let origins = (0..64)
            .flat_map(|y| (0..64).map(move |x| TileCoord::new(x, y)))
            .filter(|tile| {
                generator
                    .route_walkable(&overlay, *tile, &|| false)
                    .unwrap()
            })
            .step_by(257)
            .take(4)
            .collect::<Vec<_>>();
        assert!(!origins.is_empty(), "seed {seed} has no reference origin");
        for origin in origins {
            let tiles = reachable(&generator, &overlay, origin);
            for target in [
                TileCoord::new(1, 1),
                TileCoord::new(62, 1),
                TileCoord::new(31, 31),
                TileCoord::new(1, 62),
                TileCoord::new(62, 62),
            ] {
                let expected = tiles.iter().copied().min_by_key(|tile| {
                    let (dx, dy) = (i64::from(tile.x - target.x), i64::from(tile.y - target.y));
                    (dx * dx + dy * dy, tile.y, tile.x)
                });
                assert_eq!(
                    generator
                        .navigation_destination(&overlay, origin, target, &|| false)
                        .unwrap(),
                    expected,
                    "seed {seed}, {origin:?}->{target:?}"
                );
            }
        }
    }
}
