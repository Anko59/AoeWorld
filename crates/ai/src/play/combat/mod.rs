//! Fighting: defend the base, mass an army, attack the nearest enemy when
//! strong, and pull back when the attack is failing
//! (`ai/aoe_ai/play/combat/__init__.py`). The manager keeps no state of its
//! own: like Python's, it lives on the blackboard.
mod defence;
mod garrison;
pub mod march;
mod offence;
pub mod raid;
mod shelter;

use std::collections::{BTreeMap, BTreeSet};

use aoe_sdk::{EntityId, Event, Order, UnitTask};

use crate::context::{Context, Ids, OrderBudgetExhausted};
use crate::geometry::{centroid, dist, near_any};
use crate::view::{Tile, Unit};

/// One dispatch per raid after the settlement is clear.
pub const COUNTER_ATTACKS_LAUNCHED: &str = "counter_attacks_launched";

/// Walk the two sorted rosters together. Other views may supply units
/// in any order, which must also be the order of the resulting commands.
fn membership<'a>(
    units: &'a [Unit],
    members: &'a BTreeSet<u32>,
) -> impl Iterator<Item = (&'a Unit, bool)> {
    let ordered = units.windows(2).all(|pair| pair[0].id < pair[1].id);
    let mut cursor = members.iter().copied().peekable();
    units.iter().map(move |unit| {
        let present = if ordered {
            while cursor.next_if(|&id| id < unit.id).is_some() {}
            cursor.next_if_eq(&unit.id).is_some()
        } else {
            members.contains(&unit.id)
        };
        (unit, present)
    })
}

/// A soldier on the march: reported moving, or with the moving task.
fn walking(unit: &Unit) -> bool {
    unit.moving || unit.task == UnitTask::Moving
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CombatManager {
    /// Python's manager keeps nothing: its state is on the blackboard.
    stateless: std::marker::PhantomData<()>,
}

impl CombatManager {
    pub fn defend(&self, ctx: &mut Context<'_>) -> Result<bool, OrderBudgetExhausted> {
        if ctx.home.is_none() {
            return Ok(false);
        }
        raid::observe(ctx);
        raid::watch_sites(ctx, self)?;
        raid::respond(ctx, self)
    }

    #[cfg(test)]
    pub fn step(&self, ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
        if self.defend(ctx)? {
            return Ok(());
        }
        self.field_step(ctx)
    }

    pub fn field_step(&self, ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
        if ctx.home.is_none() {
            return Ok(());
        }
        self.protect_workers(ctx)?;
        self.answer_fire(ctx)?;
        self.recover_marches(ctx)?;
        let army: Vec<Unit> = ctx
            .army
            .iter()
            .filter(|u| u.alive && !ctx.busy.contains(&u.id))
            .cloned()
            .collect();
        if army.is_empty() && ctx.army.iter().any(|u| u.alive) {
            return Ok(());
        }
        let enemies: Vec<Unit> = ctx
            .enemies
            .iter()
            .filter(|enemy| Some(enemy.id) != ctx.scout_intercept_target)
            .cloned()
            .collect();
        self.engage(ctx, &army, &enemies)?;
        if ctx.board.cooling("allied_hold_offensive", ctx.tick) {
            return Ok(());
        }
        ctx.config.strategy.commit_army(ctx, &army)
    }

    pub(crate) fn commit_army(
        &self,
        ctx: &mut Context<'_>,
        army: &[Unit],
    ) -> Result<(), OrderBudgetExhausted> {
        let mut attack_size = ctx.config.attack_army_size;
        let countering = raid::countering(ctx);
        if countering {
            attack_size = attack_size.min(ctx.config.counter_min_soldiers);
        }
        let before = ctx.orders;
        let result = if ctx.board.attacking {
            let field = self.field_army(ctx, army);
            self.attack(ctx, &field)
        } else if army.len() >= attack_size as usize {
            let formed = self.assembled(ctx, army);
            if formed.len() >= attack_size as usize {
                let mem = &mut *ctx.board;
                mem.attacking = true;
                mem.attack_launch_size = formed.len() as u32;
                mem.attack_launch_tick = ctx.tick;
                mem.attack_members = formed.iter().map(|u| u.id).collect();
                mem.bump("attacks_launched");
                self.attack(ctx, &formed)
            } else {
                Ok(())
            }
        } else {
            Ok(())
        };
        if countering && ctx.orders > before && !ctx.board.counter_launched {
            ctx.board.counter_launched = true;
            ctx.board.bump(COUNTER_ATTACKS_LAUNCHED);
        }
        result
    }

    /// Find the strongest local muster, including troops across cell edges.
    pub fn assembled(&self, ctx: &Context<'_>, army: &[Unit]) -> Vec<Unit> {
        let size = ctx.config.army_muster_tiles;
        let home = ctx.home.unwrap_or_default();
        let mut cells: BTreeMap<Tile, Vec<&Unit>> = BTreeMap::new();
        for unit in army {
            cells
                .entry((unit.x.div_euclid(size), unit.y.div_euclid(size)))
                .or_default()
                .push(unit);
        }
        let adjacent = |cell: Tile| -> Vec<&Unit> {
            let mut found = Vec::new();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(group) = cells.get(&(cell.0 + dx, cell.1 + dy)) {
                        found.extend(group);
                    }
                }
            }
            found
        };
        // (-members, distance of the cell's middle to home, cell): lowest wins.
        let score = |cell: Tile| {
            let middle = (cell.0 * size + size / 2, cell.1 * size + size / 2);
            (-(adjacent(cell).len() as i64), dist(middle, home))
        };
        let best = cells.keys().copied().min_by(|a, b| {
            let (sa, sb) = (score(*a), score(*b));
            sa.0.cmp(&sb.0).then(sa.1.total_cmp(&sb.1)).then(a.cmp(b))
        });
        best.map_or_else(Vec::new, |cell| {
            adjacent(cell).into_iter().cloned().collect()
        })
    }

    pub fn field_army(&self, ctx: &mut Context<'_>, available: &[Unit]) -> Vec<Unit> {
        if ctx.board.attack_members.is_empty() {
            return available.to_vec();
        }
        let members = &mut ctx.board.attack_members;
        let mut field = Vec::with_capacity(members.len().min(ctx.army.len()));
        for (unit, present) in membership(&ctx.army, members) {
            if present && unit.alive {
                field.push(unit.clone());
            }
        }
        // Every member is a distinct unit. Only prune when someone left.
        if field.len() != members.len() {
            let kept = Ids::new(field.iter().map(|u| u.id));
            members.retain(|id| kept.contains(*id));
        }
        let tiles: Vec<Tile> = field.iter().map(Unit::tile).collect();
        let middle = centroid(&tiles);
        let reach = f64::from(ctx.config.army_muster_tiles);
        // Keep the original field, nearby reinforcements and the next
        // muster in that order. Each recruit is considered only once.
        let mut waiting = Vec::new();
        let prior = field.len();
        for (unit, present) in membership(available, members) {
            if present {
                continue;
            }
            if middle.is_some_and(|at| dist(unit.tile(), at) <= reach) {
                field.push(unit.clone());
            } else {
                waiting.push(unit.clone());
            }
        }
        members.extend(field[prior..].iter().map(|u| u.id));
        // Recruits that mustered at home while the army was away are the next
        // wave, not a hoard: once a muster is as strong as a launch it joins
        // the attack and marches on the same target (#1928).
        let size = ctx.config.attack_army_size as usize;
        if waiting.len() >= size {
            let wave = self.assembled(ctx, &waiting);
            if wave.len() >= size {
                let mem = &mut *ctx.board;
                mem.attack_members.extend(wave.iter().map(|u| u.id));
                mem.attack_launch_size += wave.len() as u32;
                mem.bump("attack_waves");
                field.extend(wave);
            }
        }
        field
    }

    /// A soldier hit on the march fights back, or halts when it cannot see
    /// its attacker, instead of walking on while it is killed.
    pub fn answer_fire(&self, ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
        let events = ctx.events;
        let hits: Vec<(u32, Option<u32>)> = events
            .iter()
            .filter_map(|event| match event {
                Event::UnderAttack {
                    target,
                    attacker,
                    building: false,
                    ..
                } => Some((target.0, attacker.map(|a| a.0))),
                _ => None,
            })
            .collect();
        if hits.is_empty() {
            return Ok(());
        }
        let soldiers: BTreeMap<u32, Unit> = ctx
            .army
            .iter()
            .filter(|u| u.alive)
            .map(|u| (u.id, u.clone()))
            .collect();
        let enemies: BTreeMap<u32, Unit> = ctx.enemies.iter().map(|e| (e.id, e.clone())).collect();
        for (id, attacker) in hits {
            let Some(unit) = soldiers.get(&id) else {
                continue;
            };
            if ctx.busy.contains(&unit.id) || unit.attack_target.is_some() {
                continue;
            }
            let attacker = attacker.and_then(|a| enemies.get(&a));
            if let Some(attacker) =
                attacker.filter(|a| a.alive && self.available_target(ctx, unit.id, a.id))
            {
                let order = Order::Attack {
                    unit: EntityId(unit.id),
                    target: EntityId(attacker.id),
                };
                ctx.order_or_stop("attack", order)?;
            } else if walking(unit) {
                ctx.order_or_stop(
                    "stop",
                    Order::Stop {
                        unit: EntityId(unit.id),
                    },
                )?;
                ctx.board.marched.insert(unit.id, ctx.tick);
            } else {
                continue;
            }
            ctx.board.march_progress.remove(&unit.id);
            ctx.board.bump("fire_answered");
        }
        Ok(())
    }

    /// Release accepted routes that stopped making observable progress.
    ///
    /// Formation members can remain MOVING while waiting on one another.
    /// Stop only stationary soldiers after the normal stall interval, letting
    /// the next decision plan a fresh route without interrupting a working one.
    pub fn recover_marches(&self, ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
        // The live army, by id: one walk prunes the progress of the dead.
        let live = Ids::new(ctx.army.iter().filter(|u| u.alive).map(|u| u.id));
        live.prune(&mut ctx.board.march_progress);
        let stall = ctx.config.march_stall_seconds * ctx.hz();
        // Soldiers in contact with enemies are held up by the fight, not stuck.
        let tiles: Vec<Tile> = ctx
            .enemies
            .iter()
            .filter(|e| e.alive)
            .map(Unit::tile)
            .collect();
        let contact = near_any(&tiles, f64::from(ctx.config.combat_engage_tiles));
        for index in 0..ctx.army.len() {
            let unit = &ctx.army[index];
            if !walking(unit)
                || unit.attack_target.is_some()
                || ctx.busy.contains(&unit.id)
                || (!ctx.enemies.is_empty() && contact(unit.tile()))
            {
                ctx.board.march_progress.remove(&unit.id);
                continue;
            }
            let id = unit.id;
            let position = unit.tile();
            let progress = ctx
                .board
                .march_progress
                .entry(id)
                .or_insert((position, ctx.tick));
            if dist(progress.0, position) >= 2.0 {
                *progress = (position, ctx.tick);
            }
            if ctx.tick.saturating_sub(progress.1) >= stall {
                ctx.order_or_stop("stop", Order::Stop { unit: EntityId(id) })?;
                let mem = &mut *ctx.board;
                mem.march_progress.remove(&id);
                mem.marched.remove(&id);
                mem.march_sent.remove(&id);
                mem.cool(&format!("march-alone:{id}"), ctx.tick, 2 * stall);
                // Recovery releases this soldier. Only the field can make march progress.
                mem.bump("marches_recovered");
            }
        }
        Ok(())
    }
}
