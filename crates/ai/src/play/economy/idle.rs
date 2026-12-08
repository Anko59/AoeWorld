//! Giving work to idle villagers, and what to do when nothing is known to work.
use std::collections::BTreeSet;

use aoe_sdk::{EntityId, Order, TileCoord};

use super::offices::{self, Care};
use super::{
    ASSIGN_PAUSE_SECONDS, Done, MAX_ASSIGN_PER_DECISION, counts, nearest_center, send, shares,
    since, unemployed,
};
use crate::context::Context;
use crate::geometry::{clamp_tile, ring_points};
use crate::view::{Tile, Unit};

/// Put every idle villager to work, a bounded number per decision, the least
/// served resource first.
pub fn assign_idle(ctx: &mut Context<'_>) -> Done {
    let mut idle: Vec<(u32, Unit)> = Vec::new();
    let mut builders: Vec<(u32, Unit)> = Vec::new();
    let mut walks: Vec<(Unit, Tile)> = Vec::new();
    let mut domains = offices::domains(ctx);
    let candidates: Vec<Unit> = ctx
        .villagers
        .iter()
        .filter(|v| {
            !ctx.reserved_workers.contains(&v.id) && !ctx.busy.contains(&v.id) && unemployed(v)
        })
        .cloned()
        .collect();
    let waiting: BTreeSet<u32> = candidates.iter().map(|v| v.id).collect();
    ctx.board.steward_idle.retain(|id, _| waiting.contains(id));
    for v in candidates {
        let was_builder = ctx.board.builders.remove(&v.id).is_some();
        // A Steward's villager, idle or not, is the Steward's to employ.
        if v.managed_by.is_some() && ctx.config.defer_to_steward {
            ctx.board.steward_idle.remove(&v.id);
            continue;
        }
        match offices::care(ctx, &mut domains, &v) {
            Care::Wait => continue,
            Care::Walk(door) => {
                walks.push((v, door));
                continue;
            }
            Care::Ai => {}
        }
        if was_builder {
            builders.push((v.id, v));
        } else {
            idle.push((v.id, v));
        }
    }
    for (villager, door) in walks {
        offices::walk_home(ctx, &villager, door)?;
    }
    idle.extend(builders);
    if idle.is_empty() {
        return Ok(());
    }
    let mut counts = counts(ctx);
    let shares = shares(ctx);
    let total = ctx.villagers.len().max(1) as f64;
    let pause = ASSIGN_PAUSE_SECONDS * ctx.hz();
    let alive: BTreeSet<u32> = ctx.villagers.iter().map(|v| v.id).collect();
    ctx.board.assigned.retain(|id, _| alive.contains(id));
    learn_unreachable(ctx, idle.iter().map(|(_, worker)| worker));
    let rotate = ctx.late_economy || idle.len() > MAX_ASSIGN_PER_DECISION;
    if rotate {
        idle.sort_by_key(|(id, _)| *id);
    }
    let start = if rotate {
        let after = ctx.board.idle_after + 1;
        idle.partition_point(|(id, _)| i64::from(*id) < after)
    } else {
        0
    };
    let limit = ctx.land_query_limit;
    let result = give_jobs(ctx, &idle, start, &mut counts, &shares, total, pause);
    ctx.land_query_limit = limit;
    result
}

/// The loop of `assign_idle`, whose land-query limit the caller restores.
fn give_jobs(
    ctx: &mut Context<'_>,
    idle: &[(u32, Unit)],
    start: usize,
    counts: &mut [u32; 4],
    shares: &[f64; 4],
    total: f64,
    pause: u64,
) -> Done {
    let (mut given, limit) = (0, ctx.land_query_limit);
    let large_roster = ctx.late_economy && idle.len() > MAX_ASSIGN_PER_DECISION;
    let quantum = ctx.config.idle_worker_land_queries.min((limit / 2).max(1));
    for offset in 0..idle.len() {
        let (worker_id, villager) = &idle[(start + offset) % idle.len()];
        let worker_id = *worker_id;
        let rested = match ctx.board.assigned.get(&worker_id) {
            Some(tick) => since(ctx.tick, *tick) >= pause as i64,
            None => true,
        };
        if !rested {
            continue;
        }
        if given >= MAX_ASSIGN_PER_DECISION
            || (ctx.late_economy && !large_roster && given > 0 && ctx.land_budget_exhausted())
        {
            break;
        }
        ctx.require_order_budget()?;
        ctx.board.idle_after = i64::from(worker_id);
        given += 1;
        let worker_limit = if idle.len() > 1 {
            limit.min(ctx.land_queries() + quantum)
        } else {
            limit
        };
        ctx.land_query_limit = worker_limit;
        let before = ctx.orders;
        let mut order = [0usize, 1, 2, 3];
        order.sort_by(|a, b| {
            let gap = |k: usize| shares[k] * total - f64::from(counts[k]);
            (shares[*a] <= 0.0)
                .cmp(&(shares[*b] <= 0.0))
                .then(gap(*b).total_cmp(&gap(*a)))
        });
        let mut sent = false;
        let spare = worker_limit.saturating_sub(ctx.land_queries() + 1);
        for (index, key) in order.into_iter().enumerate() {
            // Preserve a query for each fallback when a preferred resource
            // has several disconnected nodes.
            let reserve = ((order.len() - index - 1) as u32).min(spare);
            ctx.land_query_limit = worker_limit - reserve;
            if send(ctx, villager, key)? {
                counts[key] += 1;
                sent = true;
                break;
            }
        }
        ctx.land_query_limit = worker_limit;
        if !sent {
            explore(ctx, villager)?;
        }
        if ctx.orders > before {
            ctx.board.assigned.insert(worker_id, ctx.tick);
        }
        ctx.land_query_limit = limit;
    }
    Ok(())
}

/// A villager idle right after a gather order could not reach the node: leave
/// that node alone for a while instead of sending villagers there again (each
/// such trip costs the server a hopeless route search).
fn learn_unreachable<'a>(ctx: &mut Context<'_>, idle: impl Iterator<Item = &'a Unit>) {
    let alive: BTreeSet<u32> = ctx.villagers.iter().map(|v| v.id).collect();
    ctx.board.gather_sent.retain(|id, _| alive.contains(id));
    let hz = ctx.hz();
    let window = (ctx.config.gather_fail_seconds * hz) as i64;
    let settle = (2 * hz) as i64;
    let wait = ctx.config.gather_unreachable_seconds * hz;
    for villager in idle {
        let Some(last) = ctx.board.gather_sent.get(&villager.id).copied() else {
            continue;
        };
        let age = since(ctx.tick, last.1);
        if age < settle {
            continue;
        }
        ctx.board.gather_sent.remove(&villager.id);
        if age > window {
            continue;
        }
        ctx.board.cool(
            &format!("gather:{}:{}", villager.id, last.0),
            ctx.tick,
            wait,
        );
        ctx.board.bump("gather_unreachable");
    }
}

/// Nothing known to work: walk a ring around home to uncover something.
fn explore(ctx: &mut Context<'_>, villager: &Unit) -> Done {
    ctx.board.bump("explored");
    let explored = ctx.board.stats.get("explored").copied().unwrap_or(0);
    let ring = 12 + 6 * (explored / 8) as i32;
    let Some(origin) = nearest_center(ctx, villager.tile()) else {
        return Ok(());
    };
    let points = ring_points(origin, ring.min(60), 8);
    let goal = clamp_tile(
        points[(explored % points.len() as u64) as usize],
        ctx.world.map_size(),
        3,
    );
    let routed = ctx.land_reachable(villager.tile(), goal);
    let target = if routed {
        Some(goal)
    } else {
        ctx.land_frontier(villager.tile(), goal)
    };
    if let Some(target) = target {
        let target = ctx.land_hop(villager.tile(), target);
        if target != villager.tile() {
            let order = Order::Move {
                unit: EntityId(villager.id),
                to: TileCoord::new(target.0, target.1),
            };
            ctx.order_or_stop("move", order)?;
        }
    }
    Ok(())
}
