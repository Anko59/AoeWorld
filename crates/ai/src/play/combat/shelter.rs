//! Shelter exposed villagers and release only the occupants this raid sent.
use std::collections::{BTreeMap, BTreeSet};

use aoe_sdk::{EntityId, Order, TileCoord};

use super::raid::armed;
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{clamp_tile, dist2, near_any, ring_points};
use crate::view::{Building, Tile, Unit};

pub(super) fn protect(
    ctx: &mut Context<'_>,
    raiders: &[Unit],
    hit: &BTreeSet<u32>,
    outmatched: bool,
) -> Result<(), OrderBudgetExhausted> {
    let mut free = reserve(ctx);
    if hit.is_empty() && !outmatched {
        return Ok(());
    }
    let cfg = ctx.config;
    let positions: Vec<_> = raiders.iter().map(Unit::tile).collect();
    let in_danger = near_any(&positions, f64::from(cfg.raid_worker_radius));
    let site = ctx.board.raid_tile.unwrap_or_default();
    let mut workers: Vec<_> = ctx
        .villagers
        .iter()
        .filter(|v| v.alive && !ctx.busy.contains(&v.id))
        .filter_map(|v| {
            let struck = hit.contains(&v.id);
            (struck || outmatched && in_danger(v.tile()))
                .then(|| (!struck, dist2(v.tile(), site), v.id, v.clone()))
        })
        .collect();
    workers.sort_by_key(|(hit, distance, id, _)| (*hit, *distance, *id));
    let mut sent = 0;
    for (_, _, _, worker) in workers {
        if sent >= cfg.raid_worker_orders
            || ctx.orders >= ctx.order_limit
            || ctx.land_budget_exhausted()
        {
            break;
        }
        // The field army can be committed to a different town. Choose
        // shelter and escape directions against this worker's attackers.
        let local;
        let raiders = if dist2(worker.tile(), site) > i64::from(cfg.defend_radius).pow(2) {
            local = ctx
                .enemies
                .iter()
                .filter(|e| {
                    armed(e)
                        && dist2(worker.tile(), e.tile()) <= i64::from(cfg.defend_radius).pow(2)
                })
                .cloned()
                .collect::<Vec<_>>();
            &local[..]
        } else {
            raiders
        };
        let building = find_shelter(ctx, &worker, raiders, &free);
        let order = if let Some(building) = building {
            Order::Garrison {
                unit: EntityId(worker.id),
                building: EntityId(building),
            }
        } else {
            let Some(to) = escape(ctx, &worker, raiders) else {
                continue;
            };
            Order::Move {
                unit: EntityId(worker.id),
                to: TileCoord::new(to.0, to.1),
            }
        };
        ctx.order_or_stop("shelter_worker", order)?;
        if let Some(slots) = building.and_then(|id| free.get_mut(&id)) {
            *slots = slots.saturating_sub(1);
        }
        ctx.board
            .raid_workers
            .insert(worker.id, (building, ctx.tick));
        ctx.board.builders.remove(&worker.id);
        // A cancelled gather job is not evidence that the resource was unreachable.
        ctx.board.gather_sent.remove(&worker.id);
        ctx.board.assigned.remove(&worker.id);
        ctx.board.bump(if building.is_some() {
            "villagers_sheltered"
        } else {
            "villagers_pulled_back"
        });
        sent += 1;
    }
    Ok(())
}

fn find_shelter(
    ctx: &mut Context<'_>,
    worker: &Unit,
    raiders: &[Unit],
    free: &BTreeMap<u32, usize>,
) -> Option<u32> {
    let radius = i64::from(ctx.config.raid_shelter_radius).pow(2);
    let at = worker.tile();
    let danger = safety(at, raiders);
    let mut choices: Vec<Building> = ctx
        .buildings
        .iter()
        .filter(|b| {
            b.complete
                && b.hp > 0
                && free.get(&b.id).copied().unwrap_or(0) > 0
                && dist2(at, b.center()) <= radius
                && (dist2(at, b.center()) < danger || safety(b.center(), raiders) >= danger)
                && !ctx
                    .board
                    .cooling(&format!("shelter:{}:{}", worker.id, b.id), ctx.tick)
        })
        .cloned()
        .collect();
    choices.sort_by_key(|b| (dist2(at, b.center()), b.id));
    for building in choices {
        if ctx.land_reachable(at, building.center()) {
            return Some(building.id);
        }
    }
    None
}

fn escape(ctx: &mut Context<'_>, worker: &Unit, raiders: &[Unit]) -> Option<Tile> {
    let at = worker.tile();
    if raiders.is_empty() {
        return None;
    }
    let mut choices = ring_points(at, ctx.config.raid_worker_radius, 8);
    for point in &mut choices {
        *point = clamp_tile(*point, ctx.world.map_size(), 0);
    }
    choices.sort_by_key(|&to| std::cmp::Reverse(safety(to, raiders)));
    choices.into_iter().find(|&to| {
        safety(to, raiders) > safety(at, raiders)
            && ctx.world.passable(to) == Some(true)
            && !ctx.board.bad_moves.contains(&to)
            && ctx.land_reachable(at, to)
    })
}

fn safety(tile: Tile, raiders: &[Unit]) -> i64 {
    raiders
        .iter()
        .map(|e| dist2(tile, e.tile()))
        .min()
        .unwrap_or(i64::MAX)
}

/// Count actual occupants and keep in-flight moves away from economy managers.
fn reserve(ctx: &mut Context<'_>) -> BTreeMap<u32, usize> {
    let retry = ctx.config.raid_worker_retry_seconds * ctx.hz();
    let mut kept = BTreeSet::new();
    let mut free = BTreeMap::new();
    for building in ctx.buildings.iter().filter(|b| b.garrison_capacity > 0) {
        kept.extend(building.garrison.iter().map(|occupant| occupant.0));
        free.insert(
            building.id,
            usize::from(building.garrison_capacity).saturating_sub(building.garrison.len()),
        );
    }
    for worker in &ctx.villagers {
        if let Some((building, sent)) = ctx.board.raid_workers.get(&worker.id)
            && (worker.moving || ctx.tick.saturating_sub(*sent) < retry)
            && building.is_none_or(|id| free.contains_key(&id))
        {
            kept.insert(worker.id);
            ctx.busy.insert(worker.id);
            if let Some(slots) = building.and_then(|id| free.get_mut(&id)) {
                *slots = slots.saturating_sub(1);
            }
        }
    }
    ctx.board.raid_workers.retain(|id, _| kept.contains(id));
    free
}

pub(super) fn release(ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
    if ctx.board.raid_workers.is_empty() {
        return Ok(());
    }
    reserve(ctx);
    let radius = i64::from(ctx.config.raid_worker_radius).pow(2);
    let hostiles: Vec<_> = ctx.enemies.iter().filter(|e| armed(e)).cloned().collect();
    let mut ready = Vec::new();
    for building in &ctx.buildings {
        if safety(building.center(), &hostiles) <= radius {
            continue;
        }
        for (id, _, _, _) in &building.garrison {
            if ctx
                .board
                .raid_workers
                .get(id)
                .is_some_and(|(b, _)| *b == Some(building.id))
                && !ctx.board.cooling(&format!("release:{id}"), ctx.tick)
            {
                ready.push((building.id, *id));
            }
        }
    }
    let limit = ctx
        .config
        .raid_worker_orders
        .min((ctx.order_limit - ctx.orders) as usize);
    for (building, id) in ready.into_iter().take(limit) {
        let order = Order::Ungarrison {
            building: EntityId(building),
            unit: Some(EntityId(id)),
        };
        ctx.order_or_stop("release_worker", order)?;
        ctx.board.cool(
            &format!("release:{id}"),
            ctx.tick,
            ctx.config.raid_worker_retry_seconds * ctx.hz(),
        );
    }
    Ok(())
}
