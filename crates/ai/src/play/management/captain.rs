//! Captains: their settings, and the orders that march their armies.
use std::collections::BTreeSet;

use aoe_sdk::{BuildingKind, CaptainState, EntityId, Order, TileCoord, UnitKind};

use super::{Done, ManagementManager};
use crate::context::{Context, Ids};
use crate::geometry::dist;
use crate::play::combat::CombatManager;
use crate::view::{Tile, Unit};

fn formation_move(ctx: &mut Context<'_>, captain: u32, to: (i32, i32)) -> Done {
    let order = Order::FormationMove {
        units: vec![EntityId(captain)],
        formation: ctx.config.army_formation,
        to: TileCoord::new(to.0, to.1),
        queued: false,
        attack_move: true,
    };
    ctx.order_or_stop("formation_move", order).map(|_| ())
}

impl ManagementManager {
    pub fn captains(&mut self, ctx: &mut Context<'_>) -> Done {
        let cfg = ctx.config;
        let captains: Vec<Unit> = ctx
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Captain && u.alive)
            .cloned()
            .collect();
        for captain in captains {
            let enabled = cfg.captain_train
                && !(ctx.saving_castle || ctx.production_drain)
                && crate::roster::has_army_supplies(ctx, 0);
            if !ctx.board.captains.contains(&captain.id) {
                let order = Order::CaptainMix {
                    unit: EntityId(captain.id),
                    mix: cfg.captain_mix,
                };
                ctx.order_or_stop("captain_mix", order)?;
                ctx.board.captains.insert(captain.id);
            }
            let key = format!("gtrain:{}", captain.id);
            let refill = enabled
                && captain
                    .army_size
                    .is_some_and(|size| u32::from(size) < cfg.captain_refill_below)
                && !ctx.board.cooling(&key, ctx.tick);
            if ctx.board.captain_training.get(&captain.id) != Some(&enabled) || refill {
                let order = Order::CaptainTrain {
                    unit: EntityId(captain.id),
                    enabled,
                };
                ctx.order_or_stop("captain_train", order)?;
                ctx.board.captain_training.insert(captain.id, enabled);
                let wait = 30 * ctx.hz();
                ctx.board.cool(&key, ctx.tick, wait);
            }
        }
        // `army_size` only counts the commanded soldiers; the Captain seat comes first.
        let led: u64 = ctx
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Captain)
            .map(|u| u64::from(u.army_size.unwrap_or(0)))
            .sum();
        let peak = ctx.board.stats.entry("led_peak".to_owned()).or_insert(0);
        *peak = (*peak).max(led);
        Ok(())
    }

    /// March each Captain's army at the nearest known enemy building.
    pub fn lead(&mut self, ctx: &mut Context<'_>, combat: &CombatManager) -> Done {
        let cfg = ctx.config;
        let Some(home) = ctx.home else {
            return Ok(());
        };
        // A Captain whose soldiers are fighting stays with them: moving him
        // would drag the army out of the fight it is in.
        let fighting: BTreeSet<u32> = ctx
            .led
            .iter()
            .filter(|u| u.attack_target.is_some())
            .filter_map(|u| u.commanded_by)
            .collect();
        let captains: Vec<Unit> = ctx
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Captain && u.alive)
            .cloned()
            .collect();
        let hop_tiles = f64::from(cfg.march_hop_tiles);
        for captain in captains {
            if fighting.contains(&captain.id) {
                continue;
            }
            let at = captain.tile();
            if ctx.board.raid_until > ctx.tick as i64 {
                let Some(target) = ctx.board.raid_tile else {
                    continue;
                };
                let key = format!("recall-captain:{}", captain.id);
                if dist(at, target) > f64::from(cfg.defend_radius / 2)
                    && !ctx.board.cooling(&key, ctx.tick)
                {
                    let hop = ctx.land_hop(at, target);
                    if hop != at {
                        formation_move(ctx, captain.id, hop)?;
                        let wait = cfg.raid_captain_retry_seconds * ctx.hz();
                        ctx.board.cool(&key, ctx.tick, wait);
                    }
                }
                continue;
            }
            if ctx.busy.contains(&captain.id)
                || captain.captain_state != Some(CaptainState::Idle)
                || !captain.idle
            {
                continue;
            }
            let led = u32::from(captain.army_size.unwrap_or(0));
            // The threshold starts a sortie. A distant army that already
            // set out keeps its objective even after taking losses. Only
            // wait for recruits where a trainer can actually supply them.
            if led < cfg.captain_attack_army
                && (!ctx.board.captains_marching.contains(&captain.id)
                    || ctx.buildings.iter().any(|b| {
                        b.complete
                            && MUSTER_BUILDINGS.contains(&b.kind)
                            && dist(at, b.center()) <= 50.0
                    }))
            {
                ctx.board.captains_marching.remove(&captain.id);
                continue;
            }
            let goal = match combat.target_building(ctx, at, None) {
                Some(building) => {
                    if dist(at, building.center()) <= hop_tiles && building.visible {
                        building.center()
                    } else {
                        combat.approach(ctx, &building, at)
                    }
                }
                None => {
                    let (width, height) = ctx.world.map_size();
                    let far = (width - 1 - home.0, height - 1 - home.1);
                    if dist(at, far) < 15.0 {
                        (width / 2, height / 2)
                    } else {
                        far
                    }
                }
            };
            // A near goal the server refused is approached over proven land.
            let hop = if dist(at, goal) > hop_tiles || ctx.board.bad_moves.contains(&goal) {
                ctx.land_hop(at, goal)
            } else {
                goal
            };
            if hop == at {
                continue;
            }
            formation_move(ctx, captain.id, hop)?;
            ctx.board.bump("captain_marches");
            // A Captain setting out with his army is an attack launched, once
            // per outing, not once per hop.
            if ctx.board.captains_marching.insert(captain.id) {
                ctx.board.bump("attacks_launched");
            }
        }
        Ok(())
    }

    /// Send the realm's idle soldiers that belong to no army to the muster
    /// point: an army ready to march, else the main
    /// military building. Only soldiers idle for `muster_idle_seconds` count,
    /// and each order batches them all. Runs on the Captain's turn, after
    /// `lead`.
    pub fn muster(&mut self, ctx: &mut Context<'_>) -> Done {
        let cfg = ctx.config;
        let tick = ctx.tick;
        let hold = cfg.muster_idle_seconds * ctx.hz();
        let soldiers: Vec<Unit> = ctx.army.iter().filter(|u| u.alive).cloned().collect();
        // The clock runs only while a soldier stands idle: one that moved on
        // (or left the army) forgets when it went idle.
        let previous = std::mem::take(&mut ctx.board.muster_idle);
        ctx.board.muster_idle = soldiers
            .iter()
            .filter(|u| u.idle)
            .map(|u| (u.id, previous.get(&u.id).copied().unwrap_or(tick)))
            .collect();
        Ids::new(soldiers.iter().map(|u| u.id)).prune(&mut ctx.board.mustered);
        let Some(point) = muster_point(ctx) else {
            return Ok(());
        };
        let point = ctx.unrefused(point);
        let mut group: Vec<u32> = Vec::new();
        for soldier in &soldiers {
            // Only soldiers still idle carry a clock (see above).
            let Some(&since) = ctx.board.muster_idle.get(&soldier.id) else {
                continue;
            };
            if tick.saturating_sub(since) < hold
                || ctx.busy.contains(&soldier.id)
                || soldier.attack_target.is_some()
                || soldier.kind == UnitKind::Vassal
                || ctx.board.attack_members.contains(&soldier.id)
                || dist(soldier.tile(), point) <= cfg.muster_radius
            {
                continue;
            }
            group.push(soldier.id);
        }
        if group.is_empty() {
            return Ok(());
        }
        let order = Order::FormationMove {
            units: group.iter().map(|id| EntityId(*id)).collect(),
            formation: cfg.army_formation,
            to: TileCoord::new(point.0, point.1),
            queued: false,
            attack_move: true,
        };
        ctx.order_or_stop("muster", order)?;
        // The clock restarts with the order: a refused or unmet order is
        // asked again a minute later, not every decision.
        for id in &group {
            ctx.board.muster_idle.insert(*id, tick);
            ctx.board.mustered.insert(*id, tick);
        }
        ctx.board.bump_by("mustered", group.len() as u64);
        Ok(())
    }
}

/// Where idle soldiers muster: a Captain leading an attack-sized army
/// (the lowest id), else the military building nearest the Town Center: its
/// rally point, or its centre.
fn muster_point(ctx: &Context<'_>) -> Option<Tile> {
    let captain = ctx
        .units
        .iter()
        .filter(|u| {
            u.kind == UnitKind::Captain
                && u.alive
                && u32::from(u.army_size.unwrap_or(0)) >= ctx.config.captain_attack_army.max(1)
        })
        .min_by_key(|u| u.id);
    if let Some(captain) = captain {
        return Some(captain.tile());
    }
    let home = ctx.home?;
    ctx.buildings
        .iter()
        .filter(|b| b.complete && MUSTER_BUILDINGS.contains(&b.kind))
        .min_by(|a, b| dist(a.center(), home).total_cmp(&dist(b.center(), home)))
        .map(|b| b.rally_position.unwrap_or(b.center()))
}

/// The military buildings a realm musters at.
const MUSTER_BUILDINGS: [BuildingKind; 4] = [
    BuildingKind::Barracks,
    BuildingKind::Stable,
    BuildingKind::ArcheryRange,
    BuildingKind::Castle,
];
