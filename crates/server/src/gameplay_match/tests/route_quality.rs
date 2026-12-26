//! Route quality on a real map (#1936): for seeded start and goal pairs, the
//! length of the route the planner plans and of the route a unit walks, set
//! against the exact cheapest 8-connected path over the same ground and
//! step costs. It needs a stored package and skips itself without one.
//! Run it with the package directory on the first line of
//! `.cache/route-quality.conf`; the report lands in `.cache/route-quality.txt`.
use super::*;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, PlayerId, TileCoord, WorldPosition};
use aoe_map::{RoutePlanner, RoutePlannerPoll, RouteTerrain, route_neighbor_clear};
use aoe_simulation::{Terrain, UnitKind};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fmt::Write as _;
use std::path::PathBuf;

// The planner's step costs (`aoe_map::navigation`).
const ORTHOGONAL_COST: u32 = 1_024;
const DIAGONAL_COST: u32 = 1_448;

const OFFSETS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

fn heuristic(a: TileCoord, b: TileCoord) -> u64 {
    let (dx, dy) = (u64::from(a.x.abs_diff(b.x)), u64::from(a.y.abs_diff(b.y)));
    dx.min(dy) * u64::from(DIAGONAL_COST) + (dx.max(dy) - dx.min(dy)) * u64::from(ORTHOGONAL_COST)
}

/// Cheapest path cost from `from` to `to` over the planner's own edges.
fn optimal_cost(
    generator: &aoe_map::MapChunkGenerator,
    overlay: &aoe_map::ResourceOverlay,
    from: TileCoord,
    to: TileCoord,
) -> Option<u64> {
    let mut best: HashMap<TileCoord, u64> = HashMap::from([(from, 0)]);
    let mut open = BinaryHeap::from([Reverse((heuristic(from, to), 0_u64, from.y, from.x))]);
    let mut pops = 0_u32;
    while let Some(Reverse((_, cost, y, x))) = open.pop() {
        let at = TileCoord::new(x, y);
        if best.get(&at).is_some_and(|&known| known < cost) {
            continue;
        }
        if at == to {
            return Some(cost);
        }
        pops += 1;
        if pops > 6_000_000 {
            return None;
        }
        for offset in OFFSETS {
            if !route_neighbor_clear(generator, overlay, at, offset, &|| false).unwrap_or(false) {
                continue;
            }
            let next = TileCoord::new(at.x + offset.0, at.y + offset.1);
            let step = generator.route_step_cost(at, next, &|| false).ok()?;
            let total = cost + u64::from(step);
            if best.get(&next).is_none_or(|&known| total < known) {
                best.insert(next, total);
                open.push(Reverse((
                    total + heuristic(next, to),
                    total,
                    next.y,
                    next.x,
                )));
            }
        }
    }
    None
}

/// The generator with the world's shared answers: what a live order reads.
struct Live<'a> {
    generator: &'a aoe_map::MapChunkGenerator,
    answers: &'a aoe_map::PortalAnswers,
    tick: u64,
    march: bool,
}

impl RouteTerrain for Live<'_> {
    fn march_graph(&self) -> Option<(&aoe_map::PortalAnswers, u64, &aoe_map::MapChunkGenerator)> {
        // planned_cost polls to completion without advancing the world.
        self.march.then_some((self.answers, 0, self.generator))
    }
    fn route_generator(&self) -> Option<&aoe_map::MapChunkGenerator> {
        Some(self.generator)
    }
    fn shared_portal_answers(&self) -> Option<(&aoe_map::PortalAnswers, u64)> {
        Some((self.answers, self.tick))
    }
    fn shared_legs(&self) -> Option<(&aoe_map::PortalAnswers, u64, u32)> {
        Some((self.answers, self.tick, 0))
    }
    fn route_walkable(
        &self,
        overlay: &aoe_map::ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, aoe_map::EnvironmentPageError> {
        self.generator.route_walkable(overlay, tile, cancelled)
    }
    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, aoe_map::EnvironmentPageError> {
        self.generator.route_edge_clear(from, to, cancelled)
    }
    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, aoe_map::EnvironmentPageError> {
        self.generator.route_step_cost(from, to, cancelled)
    }
}

/// The route `terrain` plans, polled `budget` work at a time, as tiles and cost.
fn planned_cost(
    terrain: &dyn RouteTerrain,
    overlay: &aoe_map::ResourceOverlay,
    from: TileCoord,
    to: TileCoord,
    budget: u32,
    (lookahead, whole): (bool, bool),
) -> Option<(u64, Vec<TileCoord>)> {
    let mut planner = RoutePlanner::new(from, to, aoe_map::MAX_ROUTE_PLANNER_WORK);
    if whole {
        planner.whole_road();
    }
    let mut tiles: Vec<TileCoord> = Vec::new();
    for _ in 0..2_000_000 {
        if lookahead {
            planner.plan_ahead(terrain, overlay, budget, &|| false);
        }
        match planner.poll(terrain, overlay, budget, &|| false) {
            RoutePlannerPoll::Pending => {}
            RoutePlannerPoll::Path(path) => {
                tiles.extend(path.tiles.into_iter().skip(usize::from(!tiles.is_empty())));
                if planner.is_terminal() {
                    break;
                }
            }
            _ => return None,
        }
    }
    (tiles.last() == Some(&to)).then_some(())?;
    let cost = tiles.windows(2).try_fold(0_u64, |sum, pair| {
        let step = terrain.route_step_cost(pair[0], pair[1], &|| false).ok()?;
        Some(sum + u64::from(step))
    })?;
    Some((cost, tiles))
}

fn quantile(sorted: &[f64], per_cent: usize) -> f64 {
    sorted[((sorted.len() - 1) * per_cent) / 100]
}

fn summary(label: &str, ratios: &mut [f64], out: &mut String) {
    ratios.sort_by(f64::total_cmp);
    if ratios.is_empty() {
        return;
    }
    let over = |limit: f64| ratios.iter().filter(|&&r| r > limit).count();
    let _ = writeln!(
        out,
        "{label}: n={} p50={:.3} p90={:.3} p95={:.3} max={:.3} over1.05={} over1.25={}",
        ratios.len(),
        quantile(ratios, 50),
        quantile(ratios, 90),
        quantile(ratios, 95),
        ratios[ratios.len() - 1],
        over(1.05),
        over(1.25),
    );
}

#[tokio::test]
async fn routes_are_close_to_the_cheapest_path_on_the_real_map() {
    // The containers of the make targets pass no variables: the package
    // directory (and the sample count) are the first lines of a cache file.
    let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache");
    let Ok(config) = std::fs::read_to_string(cache.join("route-quality.conf")) else {
        eprintln!("no .cache/route-quality.conf (packages directory, samples): skipped");
        return;
    };
    let mut lines = config.lines();
    let directory = PathBuf::from(lines.next().expect("packages directory").trim());
    let packages = map_store::load(Some(&directory)).unwrap();
    let hash = packages.keys().next().expect("one package").clone();
    let mut world = HeadlessMatch::bare_world(&directory, &hash).await.unwrap();
    let samples: usize = lines
        .next()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(60);
    let budget: u32 = lines
        .next()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(65_536);
    let (min_far, max_far): (i32, i32) = (40, 260);
    let side = world.config().width_tiles;
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move |bound: i32| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % bound as u64) as i32
    };
    let mut planner_ratios = Vec::new();
    let mut world_ratios = Vec::new();
    let mut live_ratios = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let answers = aoe_map::PortalAnswers::default();
    let mut walked_ratios = [Vec::new(), Vec::new()];
    let humans = lines.next().is_none_or(|v| v.trim() != "none");
    world.set_human_seats(&if humans { vec![PlayerId(0)] } else { vec![] });
    let mut worst: Vec<(f64, TileCoord, TileCoord, f64)> = Vec::new();
    let mut out = String::new();
    let mut traces = String::new();
    let mut tried = 0;
    while tried < samples {
        let from = TileCoord::new(400 + next(side - 800), 400 + next(side - 800));
        let to = TileCoord::new(
            from.x + next(2 * max_far) - max_far,
            from.y + next(2 * max_far) - max_far,
        );
        if heuristic(from, to) < u64::from(min_far as u32) * 1024 {
            continue;
        }
        let (optimal, planned) = {
            let Terrain::Map { generator, overlay } = world.terrain() else {
                panic!("map world");
            };
            let walkable = |t| {
                generator
                    .route_walkable(overlay, t, &|| false)
                    .unwrap_or(false)
            };
            if !walkable(from) || !walkable(to) {
                continue;
            }
            let Some(optimal) = optimal_cost(generator, overlay, from, to) else {
                continue;
            };
            let tick = 10 * tried as u64 + 10;
            for (variant, march) in [(0, false), (1, true), (2, false), (3, true)] {
                let live = Live {
                    generator,
                    answers: &answers,
                    tick,
                    march,
                };
                if let Some((cost, _)) = planned_cost(
                    &live,
                    overlay,
                    from,
                    to,
                    budget,
                    (variant == 2, variant == 3),
                ) {
                    live_ratios[variant].push(cost as f64 / optimal as f64);
                }
            }
            (
                optimal,
                planned_cost(generator, overlay, from, to, budget, (false, false)),
            )
        };
        tried += 1;
        // The world's own view of the ground (gates, passability masks).
        {
            let mut planner = RoutePlanner::new(from, to, aoe_map::MAX_ROUTE_PLANNER_WORK);
            let mut tiles: Vec<TileCoord> = Vec::new();
            for _ in 0..2_000_000 {
                match world.probe_route_poll(&mut planner, budget, UnitKind::Scout, PlayerId(0)) {
                    RoutePlannerPoll::Pending => {}
                    RoutePlannerPoll::Path(path) => {
                        tiles.extend(path.tiles.into_iter().skip(usize::from(!tiles.is_empty())));
                        if planner.is_terminal() {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            if let Terrain::Map { generator, .. } = world.terrain()
                && tiles.last() == Some(&to)
            {
                let cost: u64 = tiles
                    .windows(2)
                    .map(|p| u64::from(generator.route_step_cost(p[0], p[1], &|| false).unwrap()))
                    .sum();
                world_ratios.push(cost as f64 / optimal as f64);
            }
        }
        let planner_ratio = planned.as_ref().map(|(c, _)| *c as f64 / optimal as f64);
        let planned_tiles: Vec<_> = planned
            .map(|(_, tiles)| tiles.iter().step_by(10).map(|t| (t.x, t.y)).collect())
            .unwrap_or_default();
        if let Some(ratio) = planner_ratio {
            planner_ratios.push(ratio);
        }
        // The walked length, in tiles, against the optimal cost in tiles.
        // Seat 0 is the human (guided legs); seat 1 is an AI (the march planner).
        for (slot, player) in [PlayerId(0), PlayerId(1)].into_iter().enumerate() {
            let id = world
                .spawn_kind(
                    player,
                    UnitKind::Scout,
                    WorldPosition::from_tile_center(from).unwrap(),
                )
                .unwrap();
            let goal = WorldPosition::from_tile_center(to).unwrap();
            world.issue_move(id, goal).unwrap();
            let mut previous = world.unit(id).unwrap().position;
            let mut walked = 0.0_f64;
            let mut trace = Vec::new();
            let mut events: Vec<(u32, (i32, i32), bool)> = Vec::new();
            for step in 0..30_000 {
                world.advance();
                let at = world.unit(id).unwrap().position;
                let planning = world.unit(id).unwrap().planning;
                if events.last().is_none_or(|&(_, _, was)| was != planning) {
                    events.push((
                        step,
                        (
                            at.x / FIXED_SUBUNITS_PER_TILE,
                            at.y / FIXED_SUBUNITS_PER_TILE,
                        ),
                        planning,
                    ));
                }
                if let Some(order) = world.movement_order(id) {
                    let tile = order.waypoint.tile_floor();
                    if trace
                        .last()
                        .is_none_or(|&(_, last)| last != (tile.x, tile.y))
                    {
                        trace.push((step, (tile.x, tile.y)));
                    }
                }
                walked += f64::hypot(f64::from(at.x - previous.x), f64::from(at.y - previous.y))
                    / f64::from(FIXED_SUBUNITS_PER_TILE);
                previous = at;
                if world.movement_order(id).is_none() {
                    break;
                }
            }
            let arrived = world.unit(id).unwrap().position == goal;
            let ideal = optimal as f64 / f64::from(ORTHOGONAL_COST);
            let walked_ratio = walked / ideal;
            if arrived {
                walked_ratios[slot].push(walked_ratio);
            }
            if walked_ratio > 1.3 {
                if player.0 == 0 {
                    let _ = writeln!(traces, "planner {from:?} -> {to:?}: {planned_tiles:?}");
                }
                let _ = writeln!(traces, "seat {} {from:?} -> {to:?}: {trace:?}", player.0);
                let _ = writeln!(traces, "events {} {from:?} -> {to:?}: {events:?}", player.0);
            }
            worst.push((walked_ratio, from, to, planner_ratio.unwrap_or(f64::NAN)));
            let _ = writeln!(
                out,
                "seat {} {from:?} -> {to:?} optimal {ideal:.1} planned_ratio {:?} walked {walked:.1} ratio {walked_ratio:.3} arrived {arrived}",
                player.0,
                planner_ratio.map(|r| (r * 1000.0).round() / 1000.0)
            );
        }
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    summary("planned / optimal (cost)", &mut planner_ratios, &mut out);
    summary(
        "planned with shared answers / optimal",
        &mut live_ratios[0],
        &mut out,
    );
    summary("planned as march / optimal", &mut live_ratios[1], &mut out);
    summary(
        "planned as march, whole road first / optimal",
        &mut live_ratios[3],
        &mut out,
    );
    summary(
        "planned with lookahead / optimal",
        &mut live_ratios[2],
        &mut out,
    );
    summary(
        "planned on the world view / optimal",
        &mut world_ratios,
        &mut out,
    );
    summary(
        "walked / optimal, human seat",
        &mut walked_ratios[0],
        &mut out,
    );
    summary(
        "walked / optimal, AI seat (march)",
        &mut walked_ratios[1],
        &mut out,
    );
    let _ = writeln!(out, "worst walked: {:?}", &worst[..worst.len().min(5)]);
    std::fs::write(cache.join("route-quality.txt"), &out).unwrap();
    std::fs::write(cache.join("route-quality-traces.txt"), &traces).unwrap();
    eprintln!("{out}");
}
