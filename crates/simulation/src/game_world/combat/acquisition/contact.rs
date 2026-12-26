//! Autonomous melee fights the enemy already in reach before pursuing a stale
//! choice through the front. Explicit attack orders keep their target. The
//! workers look for that enemy before the fighters take their turns (#2434).
use crate::GameWorld;
use crate::game_world::combat::{Attacker, UnitCombat, targeting::TargetArea, tick::Goal};
use aoe_core::EntityId;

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
            attacker.target = target;
            attacker.repath_tick = self.tick.0;
            attacker.far = None;
            attacker.goal_tile = None;
            self.combat.attackers.insert(id, attacker);
            self.combat.chased.insert(target);
            self.wake_formation_of(target);
            self.units[index].state.attack_target = Some(target);
            if matches!(goal, Some(Goal::Building(_))) && self.units[index].order.is_some() {
                self.index_destination(id);
            }
            changed.push(id);
        }
        attacker
    }
}

#[cfg(test)]
mod tests;
