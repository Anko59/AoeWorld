//! Generals: their settings, and the orders that march their armies.
use std::collections::BTreeSet;

use aoe_sdk::{BuildingKind, EntityId, GeneralState, Order, TileCoord, UnitKind};

use super::{Done, ManagementManager};
use crate::context::{Context, Ids};
use crate::geometry::dist;
use crate::play::combat::CombatManager;
use crate::view::{Tile, Unit};

/// How far from a General the simulation still trains soldiers for him.
const REFILL_TILES: f64 = 50.0;

fn trains_army(kind: BuildingKind) -> bool {
    matches!(
        kind,
        BuildingKind::Barracks
            | BuildingKind::ArcheryRange
            | BuildingKind::Stable
            | BuildingKind::SiegeWorkshop
            | BuildingKind::Castle
    )
}

fn formation_move(ctx: &mut Context<'_>, general: u32, to: (i32, i32)) -> Done {
    let order = Order::FormationMove {
        units: vec![EntityId(general)],
        formation: ctx.config.army_formation,
        to: TileCoord::new(to.0, to.1),
        queued: false,
        attack_move: true,
    };
    ctx.order_or_stop("formation_move", order).map(|_| ())
}

impl ManagementManager {
    pub fn generals(&mut self, ctx: &mut Context<'_>) -> Done {
        let cfg = ctx.config;
        let generals: Vec<Unit> = ctx
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::General && u.alive)
            .cloned()
            .collect();
        for general in generals {
            let enabled = cfg.general_train
                && !(ctx.saving_castle || ctx.production_drain)
                && crate::roster::has_army_supplies(ctx, 0);
            if !ctx.board.generals.contains(&general.id) {
                let order = Order::GeneralMix {
                    unit: EntityId(general.id),
                    mix: cfg.general_mix,
                };
                ctx.order_or_stop("general_mix", order)?;
                ctx.board.generals.insert(general.id);
            }
            let key = format!("gtrain:{}", general.id);
            let refill = enabled
                && general
                    .army_size
                    .is_some_and(|size| u32::from(size) < cfg.general_refill_below)
                && !ctx.board.cooling(&key, ctx.tick);
            if ctx.board.general_training.get(&general.id) != Some(&enabled) || refill {
                let order = Order::GeneralTrain {
                    unit: EntityId(general.id),
                    enabled,
                };
                ctx.order_or_stop("general_train", order)?;
                ctx.board.general_training.insert(general.id, enabled);
                let wait = 30 * ctx.hz();
                ctx.board.cool(&key, ctx.tick, wait);
            }
        }
        // `army_size` only counts the commanded soldiers; the General seat comes first.
        let led: u64 = ctx
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::General)
            .map(|u| u64::from(u.army_size.unwrap_or(0)))
            .sum();
        let peak = ctx.board.stats.entry("led_peak".to_owned()).or_insert(0);
        *peak = (*peak).max(led);
        Ok(())
    }

    /// March each General's army at the nearest known enemy building.
    pub fn lead(&mut self, ctx: &mut Context<'_>, combat: &CombatManager) -> Done {
        let cfg = ctx.config;
        let Some(home) = ctx.home else {
            return Ok(());
        };
        // A General whose soldiers are fighting stays with them: moving him
        // would drag the army out of the fight it is in.
        let fighting: BTreeSet<u32> = ctx
            .led
            .iter()
            .filter(|u| u.attack_target.is_some())
            .filter_map(|u| u.commanded_by)
            .collect();
        let generals: Vec<Unit> = ctx
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::General && u.alive)
            .cloned()
            .collect();
        let hop_tiles = f64::from(cfg.march_hop_tiles);
        for general in generals {
            if fighting.contains(&general.id) {
                continue;
            }
            let at = general.tile();
            if ctx.board.raid_until > ctx.tick as i64 {
                let Some(target) = ctx.board.raid_tile else {
                    continue;
                };
                let key = format!("recall-general:{}", general.id);
                if dist(at, target) > f64::from(cfg.defend_radius / 2)
                    && !ctx.board.cooling(&key, ctx.tick)
                {
                    let hop = ctx.land_hop(at, target);
                    if hop != at {
                        formation_move(ctx, general.id, hop)?;
                        let wait = cfg.raid_general_retry_seconds * ctx.hz();
                        ctx.board.cool(&key, ctx.tick, wait);
                    }
                }
                continue;
            }
            if ctx.busy.contains(&general.id)
                || general.general_state != Some(GeneralState::Idle)
                || !general.idle
            {
                continue;
            }
            let led = u32::from(general.army_size.unwrap_or(0));
            if led < cfg.general_attack_army {
                if led < cfg.general_retreat_army {
                    ctx.board.generals_marching.remove(&general.id);
                }
                // Too weak to attack, he can only grow beside a building that trains soldiers:
                // anywhere else he would stand in enemy land until the next raid at home.
                let refilled = led >= cfg.general_retreat_army
                    && ctx.buildings.iter().any(|b| {
                        b.complete && trains_army(b.kind) && dist(at, b.center()) <= REFILL_TILES
                    });
                if !refilled && dist(at, home) > 14.0 {
                    let hop = ctx.land_hop(at, home);
                    let order = Order::Move {
                        unit: EntityId(general.id),
                        to: TileCoord::new(hop.0, hop.1),
                    };
                    ctx.order_or_stop("move", order)?;
                }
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
            formation_move(ctx, general.id, hop)?;
            ctx.board.bump("general_marches");
            // A General setting out with his army is an attack launched, once
            // per outing, not once per hop.
            if ctx.board.generals_marching.insert(general.id) {
                ctx.board.bump("attacks_launched");
            }
        }
        Ok(())
    }

    /// Send the realm's idle soldiers that belong to no army to the muster
    /// point: the General's army when one leads soldiers, else the main
    /// military building. Only soldiers idle for `muster_idle_seconds` count,
    /// and each order batches them all. Runs on the General's turn, after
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

/// Where idle soldiers muster: the General's army when a General leads one
/// (the lowest id), else the military building nearest the Town Center: its
/// rally point, or its centre.
fn muster_point(ctx: &Context<'_>) -> Option<Tile> {
    let general = ctx
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::General && u.alive && u.army_size.unwrap_or(0) > 0)
        .min_by_key(|u| u.id);
    if let Some(general) = general {
        return Some(general.tile());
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
