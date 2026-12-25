//! The scout reveals the starting area, then rides the circle around the map
//! centre that passes through our own base, opposite side first: with villages
//! spread evenly over the map that is where the enemies are. What it uncovers
//! lands in the fog memory the SDK keeps; the combat manager targets from there
//! (`ai/aoe_ai/play/scouting.py`).
use std::f64::consts::TAU;

use aoe_sdk::{EntityId, Order, TileCoord, UnitTask, Visibility};

use crate::blackboard::ScoutLeg;
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{clamp_tile, dist, ring_points};
use crate::view::Tile;

/// Pick a public destination and let the server plan the full route.
pub fn mission_destination(ctx: &Context<'_>, goal: Tile) -> Option<Tile> {
    plausible_destinations(ctx, goal).find(|tile| !ctx.board.bad_moves.contains(tile))
}

/// The goal and the tiles around it that are not known to be blocked, the
/// nearest ring first. The server may have refused some of them.
pub fn plausible_destinations(ctx: &Context<'_>, goal: Tile) -> impl Iterator<Item = Tile> {
    let ring = |radius: i32| {
        [
            (radius, 0),
            (-radius, 0),
            (0, radius),
            (0, -radius),
            (radius, radius),
            (-radius, radius),
            (radius, -radius),
            (-radius, -radius),
        ]
    };
    std::iter::once((0, 0))
        .chain([2, 4, 8].into_iter().flat_map(ring))
        .map(move |(dx, dy)| clamp_tile((goal.0 + dx, goal.1 + dy), ctx.world.map_size(), 3))
        .filter(move |&tile| {
            ctx.world.visibility(tile) == Visibility::Unexplored
                || ctx.world.passable(tile) != Some(false)
        })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScoutManager {
    /// Python's manager keeps nothing: its state is on the blackboard.
    stateless: std::marker::PhantomData<()>,
}

impl ScoutManager {
    pub fn step(&self, ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
        if ctx.home.is_none() {
            return Ok(());
        }
        let cfg = ctx.config;
        let reach = f64::from(cfg.scout_unreachable_tiles);
        let (stall, settle) = (
            cfg.march_stall_seconds * ctx.hz(),
            cfg.scout_settle_seconds * ctx.hz(),
        );
        let scouts = ctx.scouts.clone();
        let live: Vec<u32> = scouts.iter().map(|s| s.id).collect();
        let board = &mut *ctx.board;
        board.scout_legs.retain(|id, _| live.contains(id));
        board.scout_progress.retain(|id, _| live.contains(id));
        for scout in &scouts {
            // The local explorer may be searching or waiting for new sight.
            // A defence order can still take it back before this manager runs.
            if scout.auto_scout
                || !scout.alive
                || ctx.busy.contains(&scout.id)
                || scout.attack_target.is_some()
            {
                continue;
            }
            if scout.moving || scout.task == UnitTask::Moving {
                let (mut tile, mut since) = ctx
                    .board
                    .scout_progress
                    .get(&scout.id)
                    .copied()
                    .unwrap_or((scout.tile(), ctx.tick));
                if dist(tile, scout.tile()) >= 2.0 {
                    (tile, since) = (scout.tile(), ctx.tick);
                }
                ctx.board.scout_progress.insert(scout.id, (tile, since));
                if ctx.tick.saturating_sub(since) >= stall {
                    ctx.order_or_stop(
                        "stop",
                        Order::Stop {
                            unit: EntityId(scout.id),
                        },
                    )?;
                    ctx.board.scout_progress.remove(&scout.id);
                }
                continue;
            }
            if !scout.idle {
                continue;
            }
            let from = scout.tile();
            let last = ctx.board.scout_legs.get(&scout.id).copied();
            let failures = last
                .filter(|leg| leg.from == from && leg.pending.is_none())
                .map_or(0, |leg| leg.unreachable);
            // Once both a route and its replacement fail at this origin,
            // use the ordinary exploration order to find a reachable edge
            // of the fog, even when the scout is outside our terrain view.
            if failures >= cfg.scout_unreachable_routes.max(1) && scout.can_auto_scout {
                ctx.order_or_stop(
                    "auto_scout",
                    Order::AutoScout {
                        unit: EntityId(scout.id),
                        enabled: true,
                    },
                )?;
                ctx.board.scout_legs.remove(&scout.id);
                ctx.board.scout_progress.remove(&scout.id);
                continue;
            }
            if let Some(ScoutLeg {
                to: target, sent, ..
            }) = last
                && target != from
                && ctx.tick.saturating_sub(sent) >= settle
            {
                // A frontier can be dry land but occupied by a tree. Do not
                // send the idle scout back to that same failed tile forever.
                if ctx.board.bad_moves.len() >= 4096 {
                    ctx.board.bad_moves.clear();
                }
                ctx.board.bad_moves.insert(target);
            }
            if let Some(leg) = last
                && dist(from, leg.to) > reach
            {
                // The ride ended far short of its waypoint: there is no route
                // from here, and waypoints as far away would fail the same way.
                let board = &mut *ctx.board;
                let index = board.scout_index.min(board.scout_waypoints.len());
                let rest = board.scout_waypoints.split_off(index);
                board
                    .scout_waypoints
                    .extend(rest.into_iter().filter(|p| dist(*p, from) <= reach));
            }
            if ctx.board.scout_index >= ctx.board.scout_waypoints.len() {
                ctx.board.scout_waypoints.clear();
                ctx.board.scout_index = 0;
                self.extend(ctx);
                if ctx.board.scout_waypoints.is_empty() {
                    return Ok(());
                }
            }
            let goal = ctx.board.scout_waypoints[ctx.board.scout_index];
            let mut target = if ctx.land_reachable(from, goal) {
                Some(goal)
            } else {
                ctx.land_frontier(from, goal)
            };
            if let Some(found) = target {
                let found = ctx.unrefused(found);
                target = ctx.land_reachable(from, found).then_some(found);
            }
            if target.is_none() && ctx.board.scout_stage >= 2 {
                target = mission_destination(ctx, goal);
            }
            let Some(target) = target.filter(|t| *t != from) else {
                ctx.board.scout_index += 1;
                continue;
            };
            // A blocked waypoint can alternate between the two closest
            // frontiers forever. A different waypoint may legitimately
            // require backtracking through the same tiles.
            if last.is_some_and(|leg| leg.goal == goal && leg.to == from && leg.from == target) {
                ctx.board.scout_index += 1;
                continue;
            }
            let at = TileCoord::new(target.0, target.1);
            let order = Order::Move {
                unit: EntityId(scout.id),
                to: at,
            };
            let sequence = ctx.order_or_stop("move", order)?;
            if target == goal {
                ctx.board.scout_index += 1;
            }
            ctx.board.scout_legs.insert(
                scout.id,
                ScoutLeg {
                    from,
                    to: target,
                    goal,
                    sent: ctx.tick,
                    pending: Some(sequence),
                    unreachable: if last.is_some_and(|leg| leg.to == target) {
                        0
                    } else {
                        failures
                    },
                },
            );
            ctx.board.scout_progress.insert(scout.id, (from, ctx.tick));
        }
        Ok(())
    }

    /// Queue the next leg: home ring, map circle, then ever wider rings.
    pub fn extend(&self, ctx: &mut Context<'_>) {
        let cfg = ctx.config;
        let size = ctx.world.map_size();
        let home = ctx.home.unwrap_or_default();
        let stage = ctx.board.scout_stage;
        ctx.board.scout_stage += 1;
        let ring = |radius: i32, spacing: i32| -> Vec<Tile> {
            ring_points(home, radius, spacing)
                .into_iter()
                .map(|p| clamp_tile(p, size, 3))
                .collect()
        };
        match stage {
            0 => ctx.board.scout_waypoints.extend(ring(18, 14)),
            1 => {
                let circle = self.map_circle(ctx);
                ctx.board.scout_waypoints.extend(circle);
            }
            _ => {
                let radius = cfg.scout_ring_step * (stage as i32 - 1);
                if radius > cfg.scout_max_radius {
                    ctx.board.scout_stage = 1; // start over: the fog may have changed
                    return;
                }
                ctx.board.scout_radius = radius;
                ctx.board.scout_waypoints.extend(ring(radius, 10));
            }
        }
    }

    /// Points on the circle round the map centre through home, far ones first.
    pub fn map_circle(&self, ctx: &Context<'_>) -> Vec<Tile> {
        let (width, height) = ctx.world.map_size();
        let centre = (f64::from(width) / 2.0, f64::from(height) / 2.0);
        let home = ctx.home.unwrap_or_default();
        let (dx, dy) = (f64::from(home.0) - centre.0, f64::from(home.1) - centre.1);
        let radius = dx.hypot(dy).max(f64::from(width.min(height)) / 4.0);
        let start = dy.atan2(dx);
        let count = ((2.0 * std::f64::consts::PI * radius / 40.0) as usize).max(8);
        let mut points: Vec<Tile> = (1..count)
            .map(|i| {
                let angle = start + TAU * i as f64 / count as f64;
                (
                    (centre.0 + radius * angle.cos()) as i32,
                    (centre.1 + radius * angle.sin()) as i32,
                )
            })
            .collect();
        // Walk the far half outward from the mirror point so the route stays short.
        points.sort_by(|a, b| dist(*b, home).total_cmp(&dist(*a, home)));
        points
            .into_iter()
            .map(|p| clamp_tile(p, (width, height), 3))
            .collect()
    }
}
