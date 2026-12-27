//! Autonomous melee fights the enemy already in reach before pursuing a stale
//! choice through the front. Explicit attack orders keep their target. The
//! workers look for that enemy before the fighters take their turns (#2434).
use crate::GameWorld;
use crate::game_world::combat::{Attacker, UnitCombat, targeting::TargetArea, tick::Goal};
use crate::game_world::movement_step::settling::PASS_AFTER_TICKS;
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, WorldPosition};

/// What one look round a fighter found, and how many bodies it read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::game_world::combat) struct ContactLook {
    pub(in crate::game_world::combat) target: Option<EntityId>,
    pub(in crate::game_world::combat) scanned: u32,
}

impl GameWorld {
    /// Where a fighter out of reach of its target looks for one within reach
    /// this tick, if it does.
    fn reach_of_contact(
        &self,
        index: usize,
        attacker: &Attacker,
        goal: Option<Goal>,
        stats: &UnitCombat,
    ) -> Option<TargetArea> {
        let u = self.units[index].state;
        let id = u.id;
        let ready = self.tick.0 >= self.weapon_ready_tick(index);
        if (attacker.origin.is_none() && attacker.resume.is_none())
            || !ready
            // First contact reacts immediately; repeat probes keep the bounded
            // four-tick acquisition cadence after a fighter has struck.
            || (self.units[index].next_hit_tick != 0
                && !(self.tick.0 + u64::from(id.0)).is_multiple_of(self.config.ticks(4)))
            || u.kind.is_naval()
            || !self.melee_attack_positions(&u)
        {
            return None;
        }
        let (min, range) = self.native_attack_ranges(u.player, stats);
        if goal.is_some_and(|g| {
            let distance = g.distance_squared(u.position);
            distance >= min * min && distance <= range * range
        }) {
            return None;
        }
        self.unit_observer(&u)?;
        Some(TargetArea {
            player: u.player,
            source: Goal::Unit(u.position, u.kind.collision_radius()),
            min,
            max: range,
            sight: range,
            actor: id,
            buildings_only: u.kind.targets_buildings_only(),
        })
    }

    /// The look of a fighter on a worker, from where all stand before the
    /// first fighter's turn. Nobody walks during these turns, so what it found
    /// holds until somebody kills it.
    pub(in crate::game_world::combat) fn look_for_contact(
        &self,
        id: EntityId,
        attacker: &Attacker,
    ) -> Option<ContactLook> {
        let index = *self.lookup.get(&id)?;
        let unit = self.units[index].state;
        let autonomous = attacker.origin.is_some() || attacker.resume.is_some();
        let goal = self.attack_order_goal(attacker.target, unit.player, autonomous);
        let area = self.reach_of_contact(index, attacker, goal, &self.unit_state_stats(&unit))?;
        Some(self.contact_target(&area))
    }

    /// Gives the fighter the enemy in its reach. It looks itself when no
    /// worker looked for it, or when an earlier blow took the one found.
    pub(in crate::game_world::combat) fn refresh_contact_target(
        &mut self,
        index: usize,
        mut attacker: Attacker,
        goal: Option<Goal>,
        stats: &UnitCombat,
        looked: Option<ContactLook>,
        changed: &mut Vec<EntityId>,
    ) -> Attacker {
        let Some(area) = self.reach_of_contact(index, &attacker, goal, stats) else {
            return attacker;
        };
        let id = area.actor;
        let look = looked
            .filter(|look| {
                look.target.is_none_or(|target| {
                    self.attack_order_goal(target, area.player, true).is_some()
                })
            })
            .unwrap_or_else(|| self.contact_target(&area));
        self.combat.stats.targeting_scanned += look.scanned;
        if !area.buildings_only {
            // The next look starts with other bodies of a crowded tile.
            let round = self.combat.target_rounds.entry(id).or_default();
            *round = round.saturating_add(32);
        }
        if let Some(target) = look.target {
            attacker = self.turn_to(index, attacker, target, changed);
        }
        attacker
    }

    /// Makes `target` the enemy of a fighter who chose his last one himself.
    fn turn_to(
        &mut self,
        index: usize,
        mut attacker: Attacker,
        target: EntityId,
        changed: &mut Vec<EntityId>,
    ) -> Attacker {
        let id = self.units[index].state.id;
        let at_building = self.building(attacker.target).is_some();
        attacker.target = target;
        attacker.repath_tick = self.tick.0;
        attacker.far = None;
        attacker.goal_tile = None;
        self.combat.attackers.insert(id, attacker);
        self.combat.chased.insert(target);
        self.wake_formation_of(target);
        self.units[index].state.attack_target = Some(target);
        if at_building && self.units[index].order.is_some() {
            self.index_destination(id);
        }
        changed.push(id);
        attacker
    }

    /// Comrades and rough ground can close every way to an enemy whose side is
    /// free. A fighter held up there pressed on or paced behind them, also with
    /// another enemy a step away. Once his detours and the wait for a squeeze
    /// (`settling::PASS_AFTER_TICKS`, twice) have brought him no further, he
    /// takes that one if he can walk straight up to him. Who was ordered onto
    /// one enemy keeps to him, also while he breaks a wall before him, and who
    /// defends a place takes nobody he would leave alone from there.
    pub(in crate::game_world::combat) fn turn_to_reachable_enemy(
        &mut self,
        index: usize,
        attacker: Attacker,
        changed: &mut Vec<EntityId>,
    ) -> Attacker {
        match self.reachable_enemy(index, &attacker) {
            Some(target) => {
                self.route_metrics.fighters_turned += 1;
                self.turn_to(index, attacker, target, changed)
            }
            None => attacker,
        }
    }

    fn reachable_enemy(&self, index: usize, attacker: &Attacker) -> Option<EntityId> {
        let stored = &self.units[index];
        let u = stored.state;
        let origin = attacker.origin?;
        if stored
            .obstruction
            .is_none_or(|o| o.blocked < 2 * PASS_AFTER_TICKS)
            || u.kind.is_naval()
            || !self.melee_attack_positions(&u)
        {
            return None;
        }
        self.unit_observer(&u)?;
        let (min, range) = self.native_attack_ranges(u.player, &self.unit_state_stats(&u));
        // As far as his own detours look round him (`movement_step::refinement`).
        let near = range + 2 * i64::from(FIXED_SUBUNITS_PER_TILE);
        let area = TargetArea {
            player: u.player,
            source: Goal::Unit(u.position, u.kind.collision_radius()),
            min,
            max: near,
            sight: near,
            actor: u.id,
            buildings_only: u.kind.targets_buildings_only(),
        };
        let mut enemies = Vec::new();
        self.visit_near_enemies(&area, |key| {
            if key.2 != attacker.target {
                enemies.push(key);
            }
        });
        enemies.sort_unstable();
        enemies.into_iter().map(|(_, _, id)| id).find(|&id| {
            self.keeps_after(&u, id, origin, range) && self.straight_way_to(index, id, range)
        })
    }

    /// Whether his stance lets him go after `target` (`pursuit_allowed`): who
    /// defends a place measures from there, who stands his ground from himself.
    fn keeps_after(
        &self,
        u: &crate::GameUnit,
        target: EntityId,
        origin: WorldPosition,
        range: i64,
    ) -> bool {
        let from = if u.stance == aoe_core::CombatStance::Defensive {
            origin
        } else {
            u.position
        };
        self.attack_order_goal(target, u.player, true)
            .is_some_and(|goal| {
                super::within_autonomous_pursuit(u.stance, goal.distance_squared(from), range)
            })
    }

    /// Whether a place beside `target` is free and nothing stands before it.
    fn straight_way_to(&self, index: usize, target: EntityId, range: i64) -> bool {
        let u = self.units[index].state;
        let Some(goal) = self.attack_order_goal(target, u.player, true) else {
            return false;
        };
        self.melee_positions(&u, range, &goal).any(|at| {
            self.contact_unclaimed(u.id, at)
                && self.building_step_clear(u.position.tile_floor(), at.tile_floor())
                && self
                    .unit_position_step_clear(u.kind, u.position, at)
                    .unwrap_or(false)
                && self.clear_edge(index, u.position, at, false)
        })
    }
}

#[cfg(test)]
mod tests;
