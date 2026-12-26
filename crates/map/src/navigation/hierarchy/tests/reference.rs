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

#[test]
fn endpoint_proof_follows_incoming_cliff_crossings_only() {
    let generator = cliff_fixture(|x, y| x > 0 && y > 0);
    let mut overlay = ResourceOverlay::default();
    // Exercise a dynamic centre chunk beside the rebuilt static plateau.
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(48, 48, 1, 1))
        .unwrap();
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let ground = Ground::new(&generator, &overlay, &|| false);
    assert!(ground.portals((1, 1)).unwrap().portals().any(|p| {
        p.cross == TileCoord::new(31, 31) && p.crossing_cost == 0 && !p.bidirectional
    }));
    let low = TileCoord::new(4, 4);
    let high = TileCoord::new(90, 90);
    for (from, to, end) in [(low, high, high), (high, low, TileCoord::new(32, 32))] {
        let nearest = reachable(&generator, &overlay, from)
            .into_iter()
            .min_by_key(|t| ((t.x - to.x).pow(2) + (t.y - to.y).pow(2), t.y, t.x));
        assert_eq!(nearest, Some(end));
        assert_eq!(
            generator
                .navigation_destination(&overlay, from, to, &|| false)
                .unwrap(),
            nearest
        );
    }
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
fn march_reports_an_exhausted_leg_limit_on_the_next_poll() {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    use crate::{RoutePlanner, RoutePlannerPoll};
    let generator = flat_terrain_with_water_wall(64, 32, 46);
    let answers = crate::PortalAnswers::default();
    let terrain = Army(&generator, &answers, 100);
    let mut planner = RoutePlanner::new(TileCoord::new(1, 1), TileCoord::new(20, 1), 1);
    let overlay = ResourceOverlay::default();
    for wanted in [RoutePlannerPoll::Pending, RoutePlannerPoll::SearchLimit] {
        assert_eq!(planner.poll(&terrain, &overlay, 1, &|| false), wanted);
    }
}

#[test]
fn unpaid_march_depends_on_diagonal_side_tiles() {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    use crate::{RoutePlanner, RoutePlannerPoll};
    let generator = flat_terrain_with_water_wall(64, 32, 46);
    let answers = crate::PortalAnswers::default();
    let terrain = Army(&generator, &answers, 100);
    let mut planner = RoutePlanner::new(
        TileCoord::new(0, 0),
        TileCoord::new(3, 3),
        crate::MAX_ROUTE_PLANNER_WORK,
    );
    assert!(matches!(
        planner.poll(&terrain, &ResourceOverlay::default(), 1, &|| false),
        RoutePlannerPoll::Pending
    ));
    assert!(planner.touches(aoe_core::TileRect::from_xywh(1, 0, 1, 1)));
    assert!(!planner.touches(aoe_core::TileRect::from_xywh(7, 7, 1, 1)));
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
fn march_retains_a_detour_even_at_one_step_per_poll() {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    use crate::{RoutePlanner, RoutePlannerPoll};
    let generator = flat_terrain_with_water_wall(64, 32, 46);
    let answers = crate::PortalAnswers::default();
    let terrain = Army(&generator, &answers, 100);
    let mut overlay = ResourceOverlay::default();
    for (x, y) in [(2, 0), (1, 1)] {
        overlay
            .add_footprint(aoe_core::TileRect::from_xywh(x, y, 1, 1))
            .unwrap();
    }
    let start = TileCoord::new(0, 0);
    let goal = TileCoord::new(3, 0);
    let walk = |budget| {
        let mut planner = RoutePlanner::new(start, goal, crate::MAX_ROUTE_PLANNER_WORK);
        let mut route = vec![start];
        for _ in 0..64 {
            let before = planner.work();
            let outcome = planner.poll(&terrain, &overlay, budget, &|| false);
            assert!(planner.work() - before <= budget);
            match outcome {
                RoutePlannerPoll::Pending => {}
                RoutePlannerPoll::Path(path) => {
                    assert_eq!(path.tiles.first(), route.last());
                    route.extend_from_slice(&path.tiles[1..]);
                }
                RoutePlannerPoll::Complete => {
                    assert_eq!(route.last(), Some(&goal));
                    assert!(!planner.can_cache_locally());
                    return route;
                }
                other => panic!("unexpected march outcome {other:?}"),
            }
        }
        panic!("no terminal answer, walk so far {route:?}");
    };
    assert_eq!(walk(1), walk(64));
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

#[test]
fn short_bend_across_a_chunk_seam_pays_for_the_local_detour() {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    use crate::{RoutePlanner, RoutePlannerPoll};
    // Keep the river outside this crossing. The obstruction on the
    // chunk boundary is a single building with two ways around it.
    let generator = flat_terrain_with_water_wall(64, 48, 46);
    let answers = crate::PortalAnswers::default();
    let terrain = Army(&generator, &answers, 100);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(32, 4, 1, 1))
        .unwrap();
    let from = TileCoord::new(30, 4);
    let to = TileCoord::new(35, 4);
    let route = |map: &dyn RouteTerrain| {
        let mut planner = RoutePlanner::new(from, to, crate::MAX_ROUTE_PLANNER_WORK);
        let RoutePlannerPoll::Path(path) =
            planner.poll(map, &overlay, crate::MAX_ROUTE_PLANNER_WORK, &|| false)
        else {
            panic!("expected one walk to the other side of a blocked seam")
        };
        assert_eq!(path.tiles.last(), Some(&to));
        assert_eq!(path.tiles.len(), 6);
        assert!(!path.tiles.contains(&TileCoord::new(32, 4)));
        path
    };
    assert_eq!(route(&terrain).cost, route(&generator).cost);
}

#[test]
fn a_long_march_can_stage_without_certifying_the_waypoint_as_its_goal() {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    use crate::{RoutePlanner, RoutePlannerPoll};
    use aoe_core::TileRect;
    let generator = flat_terrain_with_water_wall(1024, -1, 0);
    let answers = crate::PortalAnswers::default();
    let mut terrain = Army(&generator, &answers, 100);
    let mut overlay = ResourceOverlay::default();
    // Interrupt the initial ray, then force a detour around a long wall.
    overlay
        .add_footprint(TileRect::from_xywh(18, 60, 1, 1))
        .expect("rock");
    overlay
        .add_footprint(TileRect::from_xywh(512, 0, 1, 997))
        .expect("wall");
    let start = TileCoord::new(4, 60);
    let goal = TileCoord::new(920, 60);
    let mut walk = |overlay: &ResourceOverlay, budget: u32| {
        let mut planner = RoutePlanner::new(start, goal, crate::MAX_ROUTE_PLANNER_WORK);
        let mut at = start;
        let mut staged = false;
        let mut crossed = false;
        for _ in 0..8000 {
            // A shared frontier advances once per game tick. More polls
            // from other marchers that tick see the same pending result.
            terrain.2 += 1;
            let before = planner.work();
            let result = planner.poll(&terrain, overlay, budget, &|| false);
            assert!(planner.work() - before <= budget);
            if planner.scout_limited() {
                assert_eq!(planner.certified_destination(), None);
                staged = true;
            }
            match result {
                RoutePlannerPoll::Path(path) => {
                    assert_eq!(path.tiles.first(), Some(&at));
                    for &tile in path.tiles.iter().skip(1) {
                        let offset = (tile.x - at.x, tile.y - at.y);
                        assert!(
                            crate::route_neighbor_clear(&terrain, overlay, at, offset, &|| false)
                                .expect("step")
                        );
                        if tile.x == 512 {
                            assert!(tile.y >= 997);
                            crossed = true;
                        }
                        at = tile;
                    }
                }
                RoutePlannerPoll::Pending => {}
                RoutePlannerPoll::Complete | RoutePlannerPoll::Unreachable => {
                    assert!(staged);
                    return (at, crossed, result);
                }
                other => panic!("unexpected march outcome {other:?}"),
            }
        }
        panic!("no terminal answer");
    };
    assert_eq!(walk(&overlay, 64), (goal, true, RoutePlannerPoll::Complete));
    assert_eq!(walk(&overlay, 1), (goal, true, RoutePlannerPoll::Complete));
    overlay
        .add_footprint(TileRect::from_xywh(512, 997, 1, 27))
        .expect("close");
    assert_eq!(
        walk(&overlay, 64),
        (
            TileCoord::new(511, 60),
            false,
            RoutePlannerPoll::Unreachable
        )
    );
}
