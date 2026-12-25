//! Placing buildings: houses, camps, the mill and farms, and production
//! (`ai/aoe_ai/play/constructor.py`).
pub(crate) mod errands;
mod sites;

use std::collections::BTreeSet;

use aoe_sdk::{BuildingKind, EntityId, Order, ResourceKind, TileCoord, TileRect, UnitTask};

use super::buildorder;
use crate::blackboard::Plan;
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{dist, dist2, nearest};
use crate::view::{Node, Tile, Unit};

type Done<T = ()> = Result<T, OrderBudgetExhausted>;

/// Seconds a foundation may sit without progress before a villager is sent to it.
const FOUNDATION_STALL_SECONDS: u64 = 8;
const AGE_CAMP_RADIUS: i32 = 10;

// ----- bookkeeping ----------------------------------------------------------
/// Forget plans that came true or went stale.
pub fn refresh(ctx: &mut Context<'_>) {
    let timeout = ctx.config.plan_timeout_seconds * ctx.hz();
    let tick = ctx.tick;
    let expired: Vec<_> = ctx
        .board
        .bad_site_expiry
        .iter()
        .filter(|(_, until)| **until <= tick)
        .map(|(key, _)| key.clone())
        .collect();
    for key in expired {
        ctx.board.bad_site_expiry.remove(&key);
        ctx.board.bad_sites.remove(&key);
    }
    errands::refresh(ctx);
    let buildings = &ctx.buildings;
    ctx.board.plans.retain(|plan| {
        let seen = buildings.iter().any(|b| {
            b.kind == plan.kind && (b.x - plan.tile.0).abs() <= 1 && (b.y - plan.tile.1).abs() <= 1
        });
        !seen && tick.saturating_sub(plan.tick) < timeout
    });
}

/// Foundations of `kind` in progress or planned but not yet seen.
pub fn pending(ctx: &Context<'_>, kind: BuildingKind) -> usize {
    let unfinished = ctx
        .buildings
        .iter()
        .filter(|b| b.kind == kind && !b.complete)
        .count();
    unfinished + ctx.board.plans.iter().filter(|p| p.kind == kind).count()
}

pub fn total(ctx: &Context<'_>, kind: BuildingKind) -> usize {
    buildorder::planned_count(ctx, kind)
}

// ----- placing --------------------------------------------------------------
/// Order `builders` to raise a `kind` near `near`; false if impossible now.
pub fn place(
    ctx: &mut Context<'_>,
    kind: BuildingKind,
    near: Tile,
    builders: &[u32],
    radius: Option<i32>,
    gap: i32,
) -> Done<bool> {
    if builders.is_empty()
        || !ctx.building_available(kind)
        || ctx.board.cooling("world-limit:build", ctx.tick)
    {
        return Ok(false);
    }
    let cost = ctx.building_price(kind);
    if !ctx.can_afford_building(kind) {
        return Ok(false);
    }
    let radius = radius
        .filter(|r| *r != 0)
        .unwrap_or(ctx.config.build_search_radius);
    let Some(site) = sites::select(ctx, kind, near, builders, radius, gap) else {
        ctx.board.bump(&format!("no_site:{kind:?}"));
        return Ok(false);
    };
    ctx.spend(cost)?;
    let order = Order::Build {
        builders: builders.iter().map(|id| EntityId(*id)).collect(),
        kind,
        origin: TileCoord::new(site.0, site.1),
    };
    ctx.order_or_stop("build", order)?;
    let tick = ctx.tick;
    ctx.board.plans.push(Plan {
        kind,
        tile: site,
        tick,
    });
    ctx.board.bump("build_orders");
    Ok(true)
}

/// The villager closest to `tile` that is not already building.
pub fn builder_near(ctx: &Context<'_>, tile: Tile) -> Option<Unit> {
    crew_near(ctx, tile, 1).into_iter().next()
}

/// The `count` villagers closest to `tile` that are not already building.
pub fn crew_near(ctx: &Context<'_>, tile: Tile, count: usize) -> Vec<Unit> {
    crew_for(ctx, tile, count, None)
}

/// `crew_near`, taking those who never reached `site` only when no one else is free.
fn crew_for(ctx: &Context<'_>, tile: Tile, count: usize, site: Option<TileRect>) -> Vec<Unit> {
    let farmers: BTreeSet<u32> = ctx.board.farmers.values().copied().collect();
    let mut free: Vec<&Unit> = ctx
        .villagers
        .iter()
        .filter(|v| {
            !matches!(
                v.task,
                UnitTask::Building | UnitTask::Seeding | UnitTask::Farming
            ) && !ctx.busy.contains(&v.id)
                && !ctx.reserved_workers.contains(&v.id)
                && !farmers.contains(&v.id)
                && !ctx.board.builders.contains_key(&v.id)
        })
        .collect();
    free.sort_by_key(|v| {
        let failed = site.is_some_and(|site| errands::failed(ctx.board, v.id, site));
        (failed, dist2(v.tile(), tile))
    });
    free.into_iter().take(count).cloned().collect()
}

/// A paid camp, including an unfinished or not-yet-visible one.
pub fn camp_near(ctx: &Context<'_>, kind: BuildingKind, node: &Node) -> bool {
    ctx.buildings
        .iter()
        .any(|b| b.kind == kind && dist(b.center(), node.tile()) <= 8.0)
        || ctx
            .board
            .plans
            .iter()
            .any(|p| p.kind == kind && dist(p.tile, node.tile()) <= 8.0)
}

/// A drop-off of `kind` close to `node`, unless one is on the way.
pub fn ensure_camp(
    ctx: &mut Context<'_>,
    kind: BuildingKind,
    node: &Node,
    builder: u32,
) -> Done<bool> {
    if camp_near(ctx, kind, node) {
        return Ok(false);
    }
    let key = format!("camp:{kind:?}");
    if ctx.board.cooling(&key, ctx.tick) {
        return Ok(false);
    }
    // Saving wood is not a failed site: do not cancel that budget's priority.
    if !ctx.can_afford_building(kind) {
        return Ok(false);
    }
    let placed = place(ctx, kind, node.tile(), &[builder], Some(7), 0)?;
    if !placed {
        let wait = 4 * ctx.hz();
        ctx.board.cool(&key, ctx.tick, wait);
    }
    Ok(placed)
}

// ----- periodic needs -------------------------------------------------------
pub fn step(ctx: &mut Context<'_>) -> Done {
    if ctx.economy.is_none() || ctx.home.is_none() {
        return Ok(());
    }
    refresh(ctx);
    finish_foundations(ctx)?;
    age_requirements(ctx)?;
    production(ctx, None)
}

/// Restaff a stalled foundation when its footprint is clear.
fn finish_foundations(ctx: &mut Context<'_>) -> Done {
    let stall = FOUNDATION_STALL_SECONDS * ctx.hz();
    let foundations: Vec<_> = ctx
        .buildings
        .iter()
        .filter(|b| !b.complete)
        .map(|b| {
            (
                b.id,
                b.progress,
                b.center(),
                b.kind,
                TileRect::from_xywh(b.x, b.y, b.width, b.height),
            )
        })
        .collect();
    let alive: BTreeSet<u32> = foundations.iter().map(|f| f.0).collect();
    let mut occupied = None;
    for (id, progress, center, kind, footprint) in foundations {
        if crate::play::economy::steward_builds(kind) {
            continue; // the Steward staffs its own houses, farms and camps
        }
        let tick = ctx.tick;
        match ctx.board.progress.get(&id) {
            Some(last) if progress <= last.0 => {
                let key = format!("finish:{id}");
                if tick.saturating_sub(last.1) < stall || ctx.board.cooling(&key, tick) {
                    continue;
                }
                // Its builder is still on the way.
                if errands::on_way(ctx.board, footprint) {
                    continue;
                }
                if !matches!(kind, BuildingKind::Farm | BuildingKind::Road) {
                    let occupied = occupied.get_or_insert_with(|| {
                        ctx.units
                            .iter()
                            .chain(&ctx.enemies)
                            .filter(|unit| unit.alive)
                            .map(Unit::tile)
                            .collect::<BTreeSet<_>>()
                    });
                    if (footprint.min.x..footprint.max.x).any(|x| {
                        (footprint.min.y..footprint.max.y).any(|y| occupied.contains(&(x, y)))
                    }) {
                        continue;
                    }
                }
                // A Town Center is a settlement: staff it with a crew, not one villager.
                let crew = if kind == BuildingKind::TownCenter {
                    4
                } else {
                    1
                };
                let builders = crew_for(ctx, center, crew, Some(footprint));
                if builders.is_empty() {
                    continue;
                }
                let order = Order::Construct {
                    builders: builders.iter().map(|b| EntityId(b.id)).collect(),
                    building: EntityId(id),
                };
                ctx.order_or_stop("construct", order)?;
                ctx.board.cool(&key, tick, stall);
                ctx.board.bump("foundations_resumed");
            }
            _ => {
                ctx.board.progress.insert(id, (progress, tick));
            }
        }
    }
    ctx.board.progress.retain(|id, _| alive.contains(id));
    Ok(())
}

/// Mill and Lumber Camp in the Dark Age: the buildings Feudal Age asks for,
/// in case the offices have not raised them yet.
fn age_requirements(ctx: &mut Context<'_>) -> Done {
    let Some(home) = ctx.home else {
        return Ok(());
    };
    // Only what Feudal Age asks for: past it, the offices build their own drop-offs.
    if ctx.feudal() || ctx.villagers.len() < 8 || ctx.board.cooling("age-buildings", ctx.tick) {
        return Ok(());
    }
    for kind in [BuildingKind::LumberCamp, BuildingKind::Mill] {
        if total(ctx, kind) == 0
            && ctx.can_afford_building(kind)
            && let Some(builder) = builder_near(ctx, home)
        {
            let tile = camp_site_hint(ctx, kind, home);
            let gap = ctx.config.building_gap;
            if place(ctx, kind, tile, &[builder.id], Some(AGE_CAMP_RADIUS), gap)? {
                let wait = 2 * ctx.hz();
                ctx.board.cool("age-buildings", ctx.tick, wait);
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Near the resource the camp will serve, else beside the Town Center.
fn camp_site_hint(ctx: &mut Context<'_>, kind: BuildingKind, home: Tile) -> Tile {
    let wanted = if kind == BuildingKind::LumberCamp {
        ResourceKind::Wood
    } else {
        ResourceKind::Food
    };
    // Inside the inscribed circle no node outside the square can win.
    // A hit in a corner alone still needs the full survey.
    let local = ctx.resources_near(wanted, home, AGE_CAMP_RADIUS);
    if let Some(node) = nearest(&local, home, Node::tile)
        && dist2(node.tile(), home) <= i64::from(AGE_CAMP_RADIUS).pow(2)
    {
        return node.tile();
    }
    nearest(ctx.resources(wanted), home, Node::tile).map_or(home, Node::tile)
}

/// Build the first market before spending on discretionary construction.
pub fn fund_market(ctx: &mut Context<'_>) -> Done {
    let market = BuildingKind::Market;
    if total(ctx, market) > 0 || !buildorder::wants_urgent_market(ctx) {
        return Ok(());
    }
    production(ctx, Some(market))?;
    if total(ctx, market) == 0 {
        let have = ctx.economy.as_ref().map_or(0, |e| i64::from(e.wood));
        let free = (have - i64::from(ctx.spent[1]) - i64::from(ctx.config.expansion_wood_float))
            .max(0) as u32;
        ctx.reserve([0, free.min(ctx.building_price(market)[1]), 0, 0]);
    }
    Ok(())
}

/// Raise the production buildings the build order asks for, one at a time.
pub fn production(ctx: &mut Context<'_>, only: Option<BuildingKind>) -> Done {
    if ctx.board.cooling("production", ctx.tick) {
        return Ok(());
    }
    let wants = match only {
        None => buildorder::wanted_buildings(ctx),
        Some(kind) => vec![(kind, 1)],
    };
    for (kind, wanted) in wants {
        if total(ctx, kind) >= wanted {
            continue;
        }
        if let Some(needs) = buildorder::prerequisite(kind)
            && ctx.count(needs, true) == 0
        {
            continue;
        }
        let cost = ctx.building_price(kind);
        let first_barracks = ctx.feudal()
            && kind == BuildingKind::Barracks
            && buildorder::unpaid_age_up_barracks(ctx);
        let bootstrap = kind == BuildingKind::Market
            && ctx.feudal()
            && !ctx.castle()
            && buildorder::wants_urgent_market(ctx);
        let margin = if first_barracks || bootstrap {
            0
        } else {
            ctx.config.wood_reserve
        };
        if !ctx.can_afford([cost[0], cost[1] + margin, cost[2], cost[3]]) {
            continue;
        }
        let near = if kind == BuildingKind::Monastery {
            super::relics::monastery_anchor(ctx)
        } else {
            nearest_trainer(ctx, kind).or(ctx.home)
        };
        let Some(near) = near else {
            continue;
        };
        let gap = ctx.config.building_gap;
        if let Some(builder) = builder_near(ctx, near)
            && place(ctx, kind, near, &[builder.id], None, gap)?
        {
            let wait = 3 * ctx.hz();
            ctx.board.cool("production", ctx.tick, wait);
            return Ok(());
        }
    }
    Ok(())
}

/// The finished Town Center with the fewest buildings of `kind` near it.
fn nearest_trainer(ctx: &Context<'_>, kind: BuildingKind) -> Option<Tile> {
    let mut best: Option<(usize, Tile)> = None;
    for center in ctx
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::TownCenter && b.complete)
    {
        let crowd = ctx
            .buildings
            .iter()
            .filter(|b| b.kind == kind && dist(center.center(), b.center()) < 24.0)
            .count();
        if best.is_none_or(|(least, _)| crowd < least) {
            best = Some((crowd, center.center()));
        }
    }
    best.map(|(_, tile)| tile)
}
