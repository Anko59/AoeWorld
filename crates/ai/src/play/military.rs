//! Compose an army from completed production buildings and rally it
//! (`ai/aoe_ai/play/military.py`).
use std::collections::BTreeMap;

use aoe_sdk::{BuildingKind, EntityId, Order, RallyTarget, TileCoord, UnitKind, WorldPosition};

use super::buildorder;
use super::combat::march::{Purpose, march};
use super::combat::memory::{Cursor, membership};
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{clamp_tile, dist, nearest};
use crate::roster::{best_recruit, has_army_supplies, profile, visible_composition};
use crate::view::Tile;

type Done<T = ()> = Result<T, OrderBudgetExhausted>;

/// Give the first Castle troops access to the stockpile at any of their legal
/// sites before management units and the ordinary army.
pub fn train_first_castle_unit(ctx: &mut Context<'_>) -> Done {
    let (Some(civ), Some(economy)) = (ctx.civilisation(), &ctx.economy) else {
        return Ok(());
    };
    if !ctx.castle()
        || ctx.hold_military_training
        || ctx.free_population() == 0
        || ctx.board.cooling("world-limit:train", ctx.tick)
    {
        return Ok(());
    }
    let have = ctx.combat_lines();
    let mut recruits = BTreeMap::new();
    let first = ctx
        .buildings
        .iter()
        .filter(|building| {
            building.complete
                && building.queue_length < ctx.config.army_training_queue as usize
                && building.queued_technologies.is_empty()
                && !ctx.draining.contains(&building.id)
        })
        .filter_map(|building| {
            let kind = *recruits.entry(building.kind).or_insert_with(|| {
                if !civ.has_training(building.kind, |kind| civ.is_castle_unit(kind)) {
                    return None;
                }
                let choices: Vec<_> = ctx
                    .training_options(building.kind, economy.age)
                    .into_iter()
                    .filter(|&kind| {
                        civ.is_castle_unit(kind)
                            && ctx.land_soldier(kind)
                            && have.get(ctx.unit_profile(kind).line)
                                < ctx.config.civilisation_castle_opening_units
                    })
                    .collect();
                best_recruit(ctx, &choices, have, &Default::default(), None, None)
            });
            let kind = kind?;
            let pending = ctx.board.tracked.values().any(|tracked| {
                matches!(tracked.order, Order::Train { building: site, .. } if site.0 == building.id)
            });
            (!pending).then_some((building, kind))
        })
        .min_by_key(|(building, _)| {
            (building.queue_length, building.kind != BuildingKind::Castle, building.id)
        });
    if let Some((building, kind)) = first {
        let id = building.id;
        queue(ctx, id, kind)?;
        ctx.draining.insert(id);
    }
    Ok(())
}

/// Queue soldiers at the finished production buildings, least represented line first.
pub fn train(ctx: &mut Context<'_>) -> Done {
    if ctx.board.cooling("world-limit:train", ctx.tick) {
        return Ok(());
    }
    let cfg = ctx.config;
    let defending = buildorder::emergency_defence(ctx);
    let minimum = if defending {
        cfg.emergency_army_villagers
    } else {
        cfg.army_min_villagers
    };
    let Some(home) = ctx.home else {
        return Ok(());
    };
    let Some(eco) = ctx.economy.clone() else {
        return Ok(());
    };
    if !ctx.feudal() || ctx.villagers.len() < minimum as usize {
        return Ok(());
    }
    // Castle Age planning reserves specific resources for development. The
    // Feudal opening can still pause the whole army for its age-up.
    if ctx.hold_military_training || (ctx.saving_castle && (!ctx.castle() || ctx.center.is_none()))
    {
        return Ok(());
    }
    if !ctx.castle()
        && ctx.villagers.len() >= cfg.castle_villagers as usize
        && buildorder::castle_requirement_kinds(ctx) < 2
        && !defending
    {
        return Ok(());
    }
    if !defending && eco.food_upkeep_per_minute > 0 {
        let idle = ctx
            .army
            .iter()
            .chain(&ctx.led)
            .filter(|unit| unit.alive && unit.idle)
            .count() as u32;
        if !has_army_supplies(ctx, idle.saturating_mul(cfg.idle_army_food_reserve_minutes)) {
            return Ok(());
        }
    }
    let trainers: Vec<_> = ctx
        .buildings
        .iter()
        .filter(|b| b.complete && ctx.land_producer(b.kind))
        .cloned()
        .collect();
    if trainers.is_empty() {
        return Ok(());
    }
    let start = ctx.board.military_cursor % trainers.len();
    let mut mix = cfg.army_mix.clone();
    match mix.iter_mut().find(|(kind, _)| *kind == UnitKind::Knight) {
        Some(entry) => entry.1 = cfg.castle_knight_weight,
        None => mix.push((UnitKind::Knight, cfg.castle_knight_weight)),
    }
    let mut have = ctx.combat_lines().clone();
    let enemies = visible_composition(&ctx.enemies, |kind| !profile(kind).naval);
    let known: Vec<_> = ctx
        .enemy_buildings()
        .iter()
        .filter(|b| !ctx.board.cooling(&format!("target:{}", b.id), ctx.tick))
        .cloned()
        .collect();
    let target = known
        .iter()
        .find(|b| Some(b.id) == ctx.board.attack_target)
        .or_else(|| nearest(&known, home, |b| b.center()));
    let target_kind = target.map(|b| b.kind);
    let mut order: Vec<_> = (start..trainers.len()).chain(0..start).collect();
    if let Some(civ) = ctx.civilisation() {
        let specialist = ctx.specialist_producer(eco.age);
        let castle_first = civ.has_training(BuildingKind::Castle, |kind| civ.is_castle_unit(kind));
        order.sort_by_key(|&index| {
            let site = trainers[index].kind;
            (
                !(castle_first && site == BuildingKind::Castle),
                Some(site) != specialist,
            )
        });
    }
    for index in order {
        if ctx.orders >= ctx.order_limit {
            return Ok(());
        }
        let building = &trainers[index];
        ctx.board.military_cursor = index + 1;
        if building.queue_length >= cfg.army_training_queue as usize
            || building.researching.is_some()
            || ctx.draining.contains(&building.id)
        {
            continue;
        }
        if ctx.free_population() <= 0 {
            return Ok(());
        }
        let roster = ctx.training_options(building.kind, eco.age);
        let mut choices: Vec<UnitKind> = roster
            .iter()
            .copied()
            .filter(|kind| ctx.land_soldier(*kind))
            .collect();
        if !ctx.castle() {
            // The Feudal opening spends its early income on its core lines.
            choices.retain(|kind| {
                mix.iter()
                    .any(|(line, _)| *line == ctx.unit_profile(*kind).line)
                    || ctx.civilisation().is_some_and(|civ| {
                        civ.unit_advantage(*kind, eco.age) > cfg.civilisation_min_advantage
                    })
            });
            if ctx.board.blocked_units.contains("Spearman") && choices.contains(&UnitKind::Spearman)
            {
                choices.extend(
                    roster
                        .iter()
                        .copied()
                        .filter(|kind| ctx.unit_profile(*kind).line == UnitKind::Militia),
                );
            }
        }
        let mut kind = best_recruit(ctx, &choices, &have, &enemies, target_kind, Some(&mix[..]));
        if kind.is_none()
            && !ctx.castle()
            && !choices.is_empty()
            && choices
                .iter()
                .all(|unit| ctx.unit_price(*unit)[1] > eco.wood)
        {
            // The Barracks can still train from food and gold while timber recovers.
            let infantry: Vec<UnitKind> = roster
                .iter()
                .copied()
                .filter(|unit| ctx.unit_profile(*unit).line == UnitKind::Militia)
                .collect();
            kind = best_recruit(ctx, &infantry, &have, &enemies, target_kind, Some(&mix[..]));
        }
        let Some(kind) = kind else {
            continue;
        };
        queue(ctx, building.id, kind)?;
        have.add(ctx.unit_profile(kind).line, 1);
    }
    Ok(())
}

fn queue(ctx: &mut Context<'_>, building: u32, kind: UnitKind) -> Done {
    ctx.spend(ctx.unit_price(kind))?;
    ctx.order_or_stop(
        "train",
        Order::Train {
            building: EntityId(building),
            kind,
        },
    )?;
    ctx.queued += 1;
    ctx.board.bump("army_queued");
    Ok(())
}

// ----- rally ----------------------------------------------------------------
/// Between the Town Center and the map centre: toward where trouble comes from.
fn rally_point(ctx: &mut Context<'_>, home: Tile) -> Tile {
    rally_points(ctx, home, 1)[0]
}

/// Up to `slots` gathering tiles around the rally point, each one the server
/// has not refused and a walk from `home` reaches: recruits sent to a tile
/// inside a ring of buildings only stood outside it (#1928).
fn rally_points(ctx: &mut Context<'_>, home: Tile, slots: usize) -> Vec<Tile> {
    let size = ctx.world.map_size();
    let (cx, cy) = (size.0.div_euclid(2), size.1.div_euclid(2));
    let offset = f64::from(ctx.config.rally_offset);
    let d = dist(home, (cx, cy)).max(1.0);
    let toward =
        |from: i32, to: i32| from + (f64::from(to - from) / d * offset).round_ties_even() as i32;
    let point = (toward(home.0, cx), toward(home.1, cy));
    // Walk the point off anything the server refused as a destination.
    let mut found: Vec<Tile> = Vec::new();
    for (dx, dy) in [
        (0, 0),
        (2, 0),
        (0, 2),
        (-2, 0),
        (0, -2),
        (3, 3),
        (-3, 3),
        (3, -3),
        (-3, -3),
        (5, 0),
        (0, 5),
        (-5, 0),
        (0, -5),
    ] {
        let candidate = clamp_tile((point.0 + dx, point.1 + dy), size, 3);
        if ctx.board.bad_moves.contains(&candidate) || found.contains(&candidate) {
            continue;
        }
        // An unanswered query (the decision's budget is spent) does not block.
        if candidate != home && ctx.land_access(home, candidate) == Some(false) {
            continue;
        }
        found.push(candidate);
        if found.len() >= slots {
            break;
        }
    }
    if found.is_empty() {
        found.push(clamp_tile(point, size, 3));
    }
    found
}

/// Set one changed server-owned rally per decision, cycling over training sites.
fn rally_production(ctx: &mut Context<'_>) -> Done {
    let trainers: Vec<_> = ctx
        .buildings
        .iter()
        .filter(|b| b.complete && ctx.land_producer(b.kind))
        .cloned()
        .collect();
    if trainers.is_empty() {
        return Ok(());
    }
    let cfg = ctx.config;
    for _ in 0..cfg.rally_scan_trainers.min(trainers.len()) {
        let i = ctx.board.military_rally_cursor % trainers.len();
        ctx.board.military_rally_cursor = i + 1;
        let trainer = &trainers[i];
        let key = format!("military-rally:{}", trainer.id);
        if ctx.board.cooling(&key, ctx.tick) {
            continue;
        }
        let Some(home) = nearest(&ctx.centers, trainer.center(), |t| *t)
            .copied()
            .or(ctx.home)
        else {
            continue;
        };
        let mut point = rally_point(ctx, home);
        if dist(trainer.center(), point) > f64::from(cfg.march_hop_tiles) {
            point = rally_point(ctx, trainer.center());
        }
        if trainer.rally_position == Some(point) {
            continue;
        }
        if !ctx.land_reachable(trainer.center(), point) {
            return Ok(());
        }
        let Ok(position) = WorldPosition::from_tile_center(TileCoord::new(point.0, point.1)) else {
            return Ok(());
        };
        let order = Order::SetRally {
            building: EntityId(trainer.id),
            target: RallyTarget::Ground(position),
        };
        ctx.order_or_stop("set_rally", order)?;
        let wait = cfg.rally_retry_seconds * ctx.hz();
        ctx.board.cool(&key, ctx.tick, wait);
        return Ok(());
    }
    Ok(())
}

pub fn rally(ctx: &mut Context<'_>) -> Done {
    let Some(home) = ctx.home else {
        return Ok(());
    };
    rally_production(ctx)?;
    if ctx.board.raid_until > ctx.tick as i64 {
        return Ok(());
    }
    let points = rally_points(ctx, home, RALLY_SLOTS);
    if ctx.board.attacking && ctx.board.attack_members.is_empty() {
        return Ok(());
    }
    let stall = ctx.config.march_stall_seconds * ctx.hz();
    let tick = ctx.tick;
    let mut groups = vec![Vec::new(); points.len()];
    let mut watched = Vec::new();
    let mut settled = 0;
    let mut mustered = Cursor::new(&ctx.board.mustered, 0);
    let mut stuck = Cursor::new(&ctx.board.rally_stuck, 0);
    for (unit, member) in membership(&ctx.army, &ctx.board.attack_members) {
        let slot = unit.id as usize % points.len();
        // A soldier mustered to an army stays there: rally would walk it home.
        if !unit.alive
            || member
            || mustered.get(unit.id).is_some()
            || dist(unit.tile(), points[slot]) <= 5.0
        {
            continue;
        }
        // Idle on the same tile for the whole stall interval, near the point
        // or not: the way is jammed, and more orders will not clear it.
        let since = match stuck.get(unit.id) {
            Some(&(tile, since)) if tile == unit.tile() && unit.idle => since,
            _ => tick,
        };
        watched.push((unit.id, (unit.tile(), since)));
        if tick.saturating_sub(since) >= stall {
            settled += 1;
        } else {
            groups[slot].push(unit.clone());
        }
    }
    ctx.board.rally_stuck = watched.into_iter().collect();
    if settled > 0 {
        ctx.board.bump_by("rally_settled", settled);
    }
    for (group, point) in groups.iter().zip(&points) {
        march(ctx, group, home, *point, Purpose::Rally)?;
    }
    Ok(())
}

/// Gathering tiles recruits are spread over.
const RALLY_SLOTS: usize = 4;
