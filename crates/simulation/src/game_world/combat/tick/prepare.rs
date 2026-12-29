//! One read of each fighter for contact, cooldown and approach selection.
//! Only the weapon profile travels into the ordered part of the tick.
use super::super::{Attacker, DamageKind, UnitCombat};
use super::{ContactLook, Goal};
use crate::{GameUnit, GameWorld, UnitTask};
use aoe_core::{CombatStance, EntityId, PlayerId};

pub(in crate::game_world::combat) struct AttackRead {
    pub(in crate::game_world::combat) index: usize,
    pub(in crate::game_world::combat) goal: Option<Goal>,
    weapon: Weapon,
}

impl AttackRead {
    pub(in crate::game_world::combat) fn ranges(&self) -> (i64, i64) {
        self.weapon.ranges
    }
}

pub(super) struct Weapon {
    player: PlayerId,
    pub(super) stats: UnitCombat,
    pub(super) ranges: (i64, i64),
}

impl Weapon {
    // Research, age and team bonuses cannot advance between two blows.
    pub(super) fn matches(&self, unit: &GameUnit) -> bool {
        self.player == unit.player && self.stats.kind == unit.kind
    }
}

pub(super) struct Fighter {
    pub(super) id: EntityId,
    pub(super) waiting: Option<EntityId>,
    pub(super) looked: Option<ContactLook>,
    pub(super) search: Option<Goal>,
    pub(super) weapon: Option<Weapon>,
}

impl GameWorld {
    pub(super) fn fighter_weapon(&self, unit: &GameUnit) -> Weapon {
        let stats = self.unit_state_stats(unit);
        Weapon {
            player: unit.player,
            ranges: self.native_attack_ranges(unit.player, &stats),
            stats,
        }
    }

    pub(in crate::game_world::combat) fn read_attack(
        &self,
        id: EntityId,
        attacker: &Attacker,
    ) -> Option<AttackRead> {
        let index = *self.lookup.get(&id)?;
        let unit = &self.units[index].state;
        let autonomous = attacker.origin.is_some() || attacker.resume.is_some();
        Some(AttackRead {
            index,
            goal: self.attack_order_goal(attacker.target, unit.player, autonomous),
            weapon: self.fighter_weapon(unit),
        })
    }

    pub(super) fn prepare_fighter(&self, id: EntityId, order: &Attacker, predict: bool) -> Fighter {
        let read = self.read_attack(id, order);
        let waiting = read
            .as_ref()
            .is_some_and(|r| self.between_blows(r, order))
            .then_some(order.target);
        let active = read.as_ref().filter(|_| waiting.is_none());
        let looked = active.and_then(|r| self.look_for_contact(r, order));
        let search = active
            .filter(|_| predict)
            .and_then(|r| self.search_goal(r, order));
        Fighter {
            id,
            waiting,
            looked,
            search,
            weapon: read.map(|r| r.weapon),
        }
    }

    /// Whether `step_attacker` would leave everything as it is: the fighter
    /// stands in reach of a living target, faces it, and its weapon is not
    /// ready. In doubt the answer is no.
    pub(super) fn between_blows(&self, read: &AttackRead, attacker: &Attacker) -> bool {
        let index = read.index;
        let id = self.units[index].state.id;
        let unit = self.units[index].state;
        let now = self.tick.0;
        if attacker.in_reach_since.is_none()
            || unit.hp == 0
            || unit.task != UnitTask::Attacking
            || unit.moving
            || unit.planning
            || self.units[index].order.is_some()
            || unit.kind.is_trebuchet()
            || now >= self.weapon_ready_tick(index)
            || (unit.kind.is_siege() && self.ranks.count(id) > 0)
            || (attacker.origin.is_some() && unit.stance != CombatStance::Aggressive)
        {
            return false;
        }
        if let Some(delay) = self.attack_windup(unit.player, unit.kind) {
            let delay = (delay * u64::from(self.config.tick_hz)).div_ceil(1_000);
            let ready = self.weapon_ready_tick(index);
            let begins =
                attacker.swing_started == 0 || attacker.swing_started.saturating_add(delay) < ready;
            if begins && now.saturating_add(delay) >= ready {
                return false;
            }
        }
        let Some(goal) = read.goal else {
            return false;
        };
        let mut faced = unit;
        match goal {
            Goal::Unit(target, _) => faced.face_towards(target),
            Goal::Building(footprint) => faced.face_footprint(footprint),
        }
        let (min, range) = read.weapon.ranges;
        let distance = goal.distance_squared(unit.position);
        faced == unit
            && distance >= min * min
            && distance <= range * range
            && !self.approaching_melee_slot(index)
            && ((read.weapon.stats.attack_kind != DamageKind::Pierce
                && self.unit_projectile(unit.player, unit.kind).is_none()
                && !unit.kind.is_artillery()
                && !unit.kind.is_cannon_ship())
                || self.firing_target_visible(unit.player, id, attacker.target))
    }
}
