//! Detect incursions through the seat's fog view and recall the field force.
use std::collections::BTreeSet;

use aoe_sdk::{DiplomaticStance, Event, PlayerId, UnitKind, Visibility};

use super::march::{Purpose, march};
use super::{CombatManager, shelter};
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{dist, dist2, near_any, nearest};
use crate::roster::profile;
use crate::view::{Tile, Unit};

pub(super) fn armed(unit: &Unit) -> bool {
    let rules = profile(unit.kind);
    unit.alive && rules.armed && !rules.naval && unit.kind != UnitKind::Villager
}

pub fn observe(ctx: &mut Context<'_>) {
    let mut hits = ctx.events.iter().rev().filter_map(|event| match event {
        Event::UnderAttack {
            target,
            attacker,
            building,
            tile,
        } => Some((target.0, attacker.map(|a| a.0), *building, (tile.x, tile.y))),
        _ => None,
    });
    let Some(last) = hits.next() else { return };
    ctx.board
        .bump_by("threats_seen", 1 + hits.clone().count() as u64);
    ctx.board.threat_until = (ctx.tick + ctx.config.threat_seconds * ctx.hz()) as i64;
    ctx.board.threat_tile = Some(last.3);

    let workers: BTreeSet<u32> = ctx.villagers.iter().map(|u| u.id).collect();
    let wildlife: BTreeSet<u32> = ctx.world.animals().iter().map(|a| a.id).collect();
    let mut hostile_hits = std::iter::once(last)
        .chain(hits)
        .filter(|&(_, attacker, _, _)| attacker.is_none_or(|id| !wildlife.contains(&id)));
    let town_hit = hostile_hits
        .clone()
        .find(|&(target, _, building, _)| building || workers.contains(&target));
    // Damage near a raid can invalidate a pending counter even if only troops are hit.
    let hit = town_hit.or_else(|| {
        let raid = ctx.board.raid_tile?;
        if !countering(ctx) || ctx.board.counter_launched {
            return None;
        }
        let radius = f64::from(ctx.config.defend_radius);
        hostile_hits.find(|&(_, _, _, tile)| dist(raid, tile) <= radius)
    });
    let Some((_, attacker, _, tile)) = hit else {
        return;
    };
    let enemy = attacker
        .and_then(|id| ctx.enemies.iter().find(|e| e.id == id))
        .cloned();
    // A town contact can arrive outside the subscribed terrain and fog frame.
    if ctx.world.visibility(tile) != Visibility::Visible {
        crate::worker_view::focus_army(ctx, tile);
    }
    // Keep the field army on its current recall until that town is clear.
    // Local guards still engage at the other towns during the defence.
    if ctx.board.raid_until > ctx.tick as i64
        && !ctx.board.raid_clear_confirmed
        && ctx
            .board
            .raid_tile
            .is_some_and(|at| dist(at, tile) > f64::from(ctx.config.defend_radius))
    {
        return;
    }
    begin(ctx, tile, enemy.as_ref());
}

fn begin(ctx: &mut Context<'_>, tile: Tile, enemy: Option<&Unit>) {
    let cfg = ctx.config;
    let tick = ctx.tick as i64;
    let until = (ctx.tick + cfg.raid_hold_seconds * ctx.hz()) as i64;
    let counter_until = until + (cfg.counter_seconds * ctx.hz()) as i64;
    let board = &mut *ctx.board;
    let fresh = board
        .raid_tile
        .is_none_or(|at| board.raid_until <= tick || dist(at, tile) > f64::from(cfg.defend_radius));
    if fresh {
        board.raid_started = tick;
        board.raid_tile = Some(tile);
        board.raid_contact = None;
        board.attacking = false;
        board.attack_members.clear();
        board.attack_target = None;
        board.march_goal = None;
        board.search_index = 0;
        board.counter_owner = None;
        board.counter_bearing = None;
        board.counter_launched = false;
    }
    board.raid_until = until;
    board.raid_clear_confirmed = false;
    if let Some(enemy) = enemy {
        board.raid_contact = Some(enemy.tile());
        if board.counter_owner.is_none() {
            board.counter_owner = Some(enemy.owner);
        }
        if board.counter_owner == Some(enemy.owner) {
            let home = ctx.home.unwrap_or(tile);
            let bearing = (enemy.x - home.0, enemy.y - home.1);
            if board
                .counter_bearing
                .is_none_or(|old| dist2((0, 0), bearing) > dist2((0, 0), old))
            {
                board.counter_bearing = Some(bearing);
            }
            board.counter_until = counter_until;
        }
    }
}

pub(super) fn countering(ctx: &Context<'_>) -> bool {
    ctx.board.counter_until > ctx.tick as i64
        && ctx.board.counter_owner.is_some_and(|owner| {
            ctx.world
                .diplomacy()
                .is_none_or(|view| view.stance(PlayerId(owner)) == DiplomaticStance::Enemy)
        })
}

/// Check Town Centers every decision, and other sites at a bounded interval.
/// A lone scout draws one nearby interceptor. Armed pushes trigger a recall.
pub(super) fn watch_sites(
    ctx: &mut Context<'_>,
    manager: &CombatManager,
) -> Result<(), OrderBudgetExhausted> {
    if ctx.board.raid_until > ctx.tick as i64 || ctx.enemies.is_empty() {
        return Ok(());
    }
    let Some(home) = ctx.home else {
        return Ok(());
    };
    let cfg = ctx.config;
    let near_center = near_any(&ctx.centers, f64::from(cfg.defend_radius));
    let sweep = !ctx.board.cooling("site-watch", ctx.tick);
    let sites: Vec<Tile> = if sweep {
        ctx.board
            .cool("site-watch", ctx.tick, cfg.site_watch_seconds * ctx.hz());
        ctx.buildings.iter().map(|b| b.center()).collect()
    } else {
        Vec::new()
    };
    let near_site = near_any(&sites, f64::from(cfg.site_guard_tiles));
    let mut candidates: Vec<Unit> = ctx
        .enemies
        .iter()
        .filter(|e| armed(e) && (near_center(e.tile()) || near_site(e.tile())))
        .cloned()
        .collect();
    candidates.sort_by_key(|e| (dist2(e.tile(), home), e.id));
    let reachable = reachable(ctx, &candidates, home);
    let Some(first) = reachable.first() else {
        return Ok(());
    };
    if reachable.len() == 1 && first.kind == UnitKind::Scout && first.attack_target.is_none() {
        let scout_interception = if candidates.len() == 1 {
            ScoutInterception::AcrossTown
        } else {
            ScoutInterception::Nearby
        };
        let troops = town_defenders(
            ctx,
            first.tile(),
            threatened_town(ctx, first.tile()),
            scout_interception,
        );
        if !troops.is_empty() {
            ctx.scout_intercept_target = Some(first.id);
            if troops.iter().all(|u| u.attack_target != Some(first.id)) {
                manager.intercept(ctx, &troops, &reachable, 1)?;
            }
        }
    } else {
        begin(ctx, first.tile(), Some(first));
        ctx.board.threat_tile = Some(first.tile());
        ctx.board.threat_until = (ctx.tick + cfg.threat_seconds * ctx.hz()) as i64;
        ctx.board.bump("sites_threatened");
    }
    Ok(())
}

fn threatened_town(ctx: &Context<'_>, contact: Tile) -> Option<Tile> {
    nearest(&ctx.centers, contact, |tile| *tile)
        .copied()
        .filter(|&center| dist(center, contact) <= f64::from(ctx.config.defend_radius))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScoutInterception {
    None,
    Nearby,
    AcrossTown,
}

fn town_defenders(
    ctx: &Context<'_>,
    contact: Tile,
    town: Option<Tile>,
    scout_interception: ScoutInterception,
) -> Vec<Unit> {
    let radius = f64::from(ctx.config.defend_radius);
    let close = |u: &Unit| dist(u.tile(), contact) <= radius;
    let same_town = |u: &Unit| town.is_some_and(|at| dist(u.tile(), at) <= radius);
    let mut troops: Vec<_> = ctx
        .army
        .iter()
        .filter(|u| u.alive && (close(u) || same_town(u)))
        .map(|u| (false, u))
        .chain(
            ctx.scouts
                .iter()
                .filter(|u| scout_interception != ScoutInterception::None && u.alive)
                .filter_map(|u| {
                    let across_town = !close(u);
                    (!across_town
                        || scout_interception == ScoutInterception::AcrossTown && same_town(u))
                    .then_some((across_town, u))
                }),
        )
        .collect();
    // Keep the existing interceptors ahead of the scouts exploring across town.
    troops.sort_by_key(|(across_town, u)| (*across_town, dist2(u.tile(), contact), u.id));
    troops.into_iter().map(|(_, u)| u.clone()).collect()
}

/// Send spare local troops before recalling field soldiers to the active raid.
fn guard_other_towns(
    ctx: &mut Context<'_>,
    manager: &CombatManager,
    raid: Tile,
) -> Result<(), OrderBudgetExhausted> {
    let radius = f64::from(ctx.config.defend_radius);
    let mut contacts: Vec<(Unit, Tile)> = ctx
        .enemies
        .iter()
        .filter(|u| armed(u) && dist(u.tile(), raid) > radius)
        .filter_map(|u| {
            let town = threatened_town(ctx, u.tile())?;
            Some((u.clone(), town))
        })
        .collect();
    contacts.sort_by_key(|(u, town)| (dist2(u.tile(), *town), u.id));
    for (raider, town) in contacts {
        if ctx.orders >= ctx.order_limit {
            break;
        }
        let scout_interception = if raider.kind == UnitKind::Scout && raider.attack_target.is_none()
        {
            ScoutInterception::Nearby
        } else {
            ScoutInterception::None
        };
        let troops = town_defenders(ctx, raider.tile(), Some(town), scout_interception);
        if troops.iter().all(|u| u.attack_target != Some(raider.id)) {
            manager.intercept(ctx, &troops, std::slice::from_ref(&raider), 1)?;
        }
    }
    Ok(())
}

/// Check the nearest few visible hostiles against the nearest settlement.
/// Hostiles outside the shortlist still count toward the force at that site.
fn reachable(ctx: &mut Context<'_>, visible: &[Unit], site: Tile) -> Vec<Unit> {
    let budget = (ctx.config.land_queries_per_decision / 4).max(1) as usize;
    let before = ctx.land_queries();
    let mut found = Vec::new();
    for enemy in visible {
        if found.len() >= budget || (ctx.land_queries() - before) as usize >= budget {
            break;
        }
        let anchor = threatened_town(ctx, enemy.tile())
            .or_else(|| {
                ctx.buildings
                    .iter()
                    .min_by_key(|b| (dist2(b.center(), enemy.tile()), b.id))
                    .map(|b| b.center())
                    .filter(|&center| {
                        dist(center, enemy.tile()) <= f64::from(ctx.config.site_guard_tiles)
                    })
            })
            .unwrap_or(site);
        if ctx.land_reachable(anchor, enemy.tile())
            || (!ctx.world.land_known(anchor) || !ctx.world.land_known(enemy.tile()))
                && ctx.world.passable(enemy.tile()) != Some(false)
                && dist(anchor, enemy.tile()) <= f64::from(ctx.config.defend_radius)
        {
            found.push(enemy.clone());
        }
    }
    found
}

pub(super) fn respond(
    ctx: &mut Context<'_>,
    manager: &CombatManager,
) -> Result<bool, OrderBudgetExhausted> {
    ctx.board.raid_help = None;
    let cfg = ctx.config;
    let Some(at) = ctx.board.raid_tile else {
        return Ok(false);
    };
    let near_raid =
        |enemy: &Unit| armed(enemy) && dist(enemy.tile(), at) <= f64::from(cfg.defend_radius);
    if ctx.board.raid_until <= ctx.tick as i64 {
        if !ctx.board.counter_launched
            && ctx.board.counter_owner.is_some()
            && ctx.world.visibility(ctx.board.raid_contact.unwrap_or(at)) != Visibility::Visible
            && (!ctx.board.raid_clear_confirmed || ctx.enemies.iter().any(near_raid))
        {
            ctx.board.counter_owner = None;
        }
        shelter::release(ctx)?;
        return Ok(false);
    }
    let mut visible: Vec<Unit> = ctx
        .enemies
        .iter()
        .filter(|e| near_raid(e))
        .cloned()
        .collect();
    // A visible empty contact can be confirmed before the defence hold ends.
    // A new hit renews the hold and rules out confirming it on this decision.
    if !visible.is_empty() {
        ctx.board.raid_clear_confirmed = false;
    } else if ctx.board.raid_until < (ctx.tick + cfg.raid_hold_seconds * ctx.hz()) as i64
        && ctx
            .board
            .raid_contact
            .is_some_and(|contact| ctx.world.visibility(contact) == Visibility::Visible)
    {
        ctx.board.raid_clear_confirmed = true;
    }
    visible.sort_by_key(|e| (dist2(e.tile(), at), e.id));
    let raiders = reachable(ctx, &visible, at);
    let goal = nearest(&raiders, at, Unit::tile).map_or(at, Unit::tile);
    if let Some(enemy) = raiders.first() {
        begin(ctx, at, Some(enemy));
    }
    let (nearby, remote): (Vec<_>, Vec<_>) = ctx
        .army
        .iter()
        .filter(|u| u.alive)
        .cloned()
        .partition(|unit| dist(unit.tile(), goal) <= f64::from(cfg.defend_radius));
    let local_power = nearby
        .iter()
        .chain(&ctx.led)
        .filter(|u| u.alive && dist(u.tile(), goal) <= f64::from(cfg.defend_radius))
        .count();
    let outmatched = !raiders.is_empty() && visible.len() > local_power * 2;
    let hits: BTreeSet<u32> = ctx
        .events
        .iter()
        .filter_map(|event| match event {
            Event::UnderAttack {
                target,
                building: false,
                ..
            } => Some(target.0),
            _ => None,
        })
        .collect();
    // Reinforcements may still be marching elsewhere. Judge a struck
    // worker's need for help against the soldiers at that worker's town.
    let undefended = ctx.villagers.iter().find(|v| {
        hits.contains(&v.id)
            && !ctx
                .army
                .iter()
                .chain(&ctx.led)
                .any(|u| u.alive && dist(u.tile(), v.tile()) <= f64::from(cfg.defend_radius))
    });
    ctx.board.raid_help = if let Some(worker) = undefended {
        let owner = ctx.events.iter().rev().find_map(|event| match event {
            Event::UnderAttack {
                target,
                attacker: Some(id),
                building: false,
                ..
            } if target.0 == worker.id => {
                ctx.enemies.iter().find(|e| e.id == id.0).map(|e| e.owner)
            }
            _ => None,
        });
        Some((worker.tile(), owner))
    } else {
        outmatched.then_some((at, ctx.board.counter_owner))
    };
    let danger = if raiders.is_empty() {
        &raiders
    } else {
        &visible
    };
    let limit = ctx.land_query_limit;
    let spent = ctx.land_queries();
    let left = limit.saturating_sub(spent);
    ctx.land_query_limit = spent + cfg.raid_worker_land_queries.min(left / 2);
    let protected = shelter::protect(ctx, danger, &hits, outmatched);
    ctx.land_query_limit = limit;
    protected?;
    manager.engage(ctx, &nearby, &raiders)?;
    manager.intercept(ctx, &nearby, &raiders, usize::MAX)?;
    if local_power > 0 && !outmatched && !raiders.is_empty() {
        // A scout can draw a pursuer beyond the soldiers while it keeps exploring.
        for scout in ctx.scouts.clone() {
            if scout.alive
                && dist(scout.tile(), at) <= f64::from(cfg.defend_radius)
                && let Some(pursuer) = raiders
                    .iter()
                    .filter(|enemy| enemy.attack_target == Some(scout.id))
                    .min_by_key(|enemy| (dist2(scout.tile(), enemy.tile()), enemy.id))
            {
                manager.intercept(ctx, &[scout], std::slice::from_ref(pursuer), 1)?;
            }
        }
    }
    let spent = ctx.land_queries();
    let remaining = limit.saturating_sub(spent);
    ctx.land_query_limit = spent + (cfg.land_queries_per_decision / 4).min(remaining / 2);
    let other_towns = guard_other_towns(ctx, manager, at);
    ctx.land_query_limit = limit;
    other_towns?;
    march(ctx, &remote, at, goal, Purpose::Recall)?;
    ctx.board.bump("raid_defences");
    Ok(true)
}
