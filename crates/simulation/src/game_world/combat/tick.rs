//! Per-tick attack resolution for units that hold an attack order.
mod prepare;
#[path = "tick/pursuit.rs"]
mod pursuit;
use super::{Attacker, acquisition::ContactLook, targeting::BuildingTargets};
use crate::{GameWorld, UnitTask};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, TileRect, WorldPosition};
pub(super) use prepare::AttackRead;
use prepare::{Fighter, Weapon};

#[cfg(test)]
mod tests;

/// Spans around the stages of the combat phase, one each per tick, timed in
/// replays and headless games and never on a live server.
pub const COMBAT_SPANS: [&str; 14] = [
    "combat_garrisons",
    "combat_projectiles",
    "combat_held",
    "combat_acquisition",
    "combat_pick",
    "combat_prefetch",
    "combat_attackers",
    "combat_towers",
    "combat_blasts",
    "combat_aid",
    "combat_healing",
    "combat_regeneration",
    "combat_sieges",
    "combat_surrender",
];

/// What an attacker is walking to and hitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Goal {
    Unit(WorldPosition, i32),
    Building(TileRect),
}

impl Goal {
    pub(crate) fn distance_squared(&self, from: WorldPosition) -> i64 {
        let (x, y) = (i64::from(from.x), i64::from(from.y));
        let (cx, cy) = match *self {
            Goal::Unit(at, _) => (i64::from(at.x), i64::from(at.y)),
            Goal::Building(rect) => {
                let tile = i64::from(FIXED_SUBUNITS_PER_TILE);
                (
                    x.clamp(i64::from(rect.min.x) * tile, i64::from(rect.max.x) * tile),
                    y.clamp(i64::from(rect.min.y) * tile, i64::from(rect.max.y) * tile),
                )
            }
        };
        (x - cx) * (x - cx) + (y - cy) * (y - cy)
    }
    pub(in crate::game_world) fn centre(&self) -> WorldPosition {
        match *self {
            Goal::Unit(at, _) => at,
            Goal::Building(rect) => WorldPosition::new(
                (rect.min.x + rect.max.x) * FIXED_SUBUNITS_PER_TILE / 2,
                (rect.min.y + rect.max.y) * FIXED_SUBUNITS_PER_TILE / 2,
            ),
        }
    }
}

/// Whether an attacker standing on `here` needs a new route to go to `at`.
pub(super) fn stale_approach(
    order: Option<crate::MovementOrder>,
    at: WorldPosition,
    here: aoe_core::TileCoord,
) -> bool {
    let Some(order) = order else {
        return true;
    };
    let to = at.tile_floor();
    let moved = (order.target_tile.x - to.x)
        .abs()
        .max((order.target_tile.y - to.y).abs());
    let remaining = (here.x - to.x).abs().max((here.y - to.y).abs());
    moved > remaining / 4
        || (remaining <= 4
            && super::super::movement_step::slots::squared(order.destination, at) > 128 * 128)
}

impl GameWorld {
    pub(crate) fn advance_combat(&mut self, changed: &mut Vec<EntityId>) {
        self.combat.stats = Default::default();
        let (rehomed, woken) = self.combat.quiet.take_rehomed();
        self.combat.stats.roaming_rehomed = rehomed;
        self.combat.stats.roaming_woken = woken;
        self.combat.contacts.open();
        if self.tick.0.is_multiple_of(256) {
            self.combat.refused.forget();
        }
        self.advance_projectiles(changed);
        let now = self.tick.0;
        while let Some(&(due, id)) = self.combat.dying.first() {
            if due > now {
                break;
            }
            self.combat.dying.pop_first();
            self.remove_unit(id);
        }
        self.advance_held_battles(changed);
        let span = self.combat_span("combat_acquisition");
        self.advance_acquisition(changed);
        drop(span);
        // Melee retaliation created during this loop acts next tick;
        // projectile reactions and acquisition already join this snapshot.
        // Held fighters strike in their battle's rounds instead (`office`).
        let span = self.combat_span("combat_pick");
        let world = &*self;
        let predict = world.prefetch_fight(world.combat.attackers.len());
        let fights = world.combat.attackers.par_filter_map(|id, order| {
            (!world.combat.held.holds(id)
                && world
                    .rides
                    .since(id)
                    .map_or_else(|| !world.field_approach_waiting(id), |since| since == now))
            .then(|| world.prepare_fighter(id, order, predict))
        });
        drop(span);
        let span = self.combat_span("combat_prefetch");
        let active = fights.iter().filter(|f| f.waiting.is_none()).count();
        if self.prefetch_fight(active) {
            self.prepare_searches(fights.iter().filter_map(|f| Some((f.id, f.search?))));
        }
        drop(span);
        let span = self.combat_span("combat_attackers");
        for Fighter {
            id,
            waiting,
            looked,
            weapon,
            ..
        } in fights
        {
            // An earlier blow may have killed this target since the workers
            // looked. The survivor must release or replace it on this tick.
            if let Some(target) = waiting
                && self
                    .unit(id)
                    .is_some_and(|u| u.attack_target == Some(target))
                && self.unit(target).map_or_else(
                    || {
                        self.economy
                            .buildings
                            .get(&target)
                            .is_some_and(|b| b.hp > 0)
                    },
                    |u| u.hp > 0,
                )
            {
                self.combat.stats.attackers += 1;
                self.combat.stats.attackers_waiting += 1;
            } else {
                self.step_attacker(id, now, looked, weapon, changed);
                self.search_reopened();
            }
        }
        drop(span);
        self.discard_attack_plans();
        let span = self.combat_span("combat_towers");
        self.advance_towers(changed);
        drop(span);
        self.run_incendiary_blasts(changed);
        self.answer_ally_attacks(changed);
        self.advance_healing(changed);
        self.advance_regeneration(changed);
        self.combat.contacts.close();
        // Movement looked at the queues before this step. Waiting for its
        // next look would let the unit pick another fight first.
        let mut released = std::mem::take(&mut self.combat.released);
        self.resume_queued_moves(&mut released);
        changed.append(&mut released);
    }

    /// One span per combat stage and tick: a clock read per unit would
    /// cost more than the work it measures.
    fn combat_span(&self, name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        self.planning_probe
            .as_ref()
            .and_then(|probe| probe.movement_span(name))
    }

    /// `looked` is what a worker saw within its reach before the first turn.
    fn step_attacker(
        &mut self,
        id: EntityId,
        now: u64,
        looked: Option<ContactLook>,
        prepared: Option<Weapon>,
        changed: &mut Vec<EntityId>,
    ) {
        let (Some(&index), Some(attacker)) = (
            self.lookup.get(&id),
            self.combat.attackers.get(&id).copied(),
        ) else {
            self.combat.crowds.remove(&id);
            self.combat.attackers.remove(&id);
            return;
        };
        let source = self.units[index].state;
        if source.kind.is_trebuchet() && self.trebuchet_transforming(id) {
            return;
        }
        let autonomous = attacker.origin.is_some() || attacker.resume.is_some();
        let original_goal = self.attack_order_goal(attacker.target, source.player, autonomous);
        // An earlier fighter can kill or convert a target. Always read
        // the live goal. Only the weapon of an unchanged owner and kind
        // survives the read pass.
        let weapon = prepared
            .filter(|w| w.matches(&source))
            .unwrap_or_else(|| self.fighter_weapon(&source));
        let stats = weapon.stats;
        let original_target = attacker.target;
        let attacker = self.refresh_contact_target(
            index,
            attacker,
            original_goal,
            weapon.ranges,
            looked,
            changed,
        );
        let before = self.units[index].state;
        self.combat.stats.attackers += 1;
        let goal = if attacker.target == original_target {
            original_goal
        } else {
            self.attack_order_goal(attacker.target, before.player, autonomous)
        };
        let Some(goal) = goal else {
            self.end_attack(id, changed);
            // An attack-move member keeps its continuation and a queued leg
            // comes next; only a free-standing fighter picks on through
            // ordinary acquisition.
            if attacker.resume.is_none() && !self.move_queues.contains_key(&id) {
                self.next_target_after_kill(
                    id,
                    attacker.origin.unwrap_or(source.position),
                    changed,
                );
            }
            return;
        };
        if !self.pursuit_allowed(id, goal, changed) {
            return;
        }
        if (stats.attack_kind == super::DamageKind::Pierce
            || self.unit_projectile(before.player, before.kind).is_some()
            || before.kind.is_artillery()
            || before.kind.is_cannon_ship())
            && !self.firing_target_visible(before.player, id, attacker.target)
        {
            self.end_attack(id, changed);
            return;
        }
        let (min, range) = weapon.ranges;
        let distance = goal.distance_squared(before.position);
        // Outside reach this branch must approach regardless of endpoint space.
        let approaching_slot = distance <= range * range && self.approaching_melee_slot(index);
        if distance > range * range || approaching_slot {
            self.approach(id, index, attacker, goal, now, changed);
            if !self.can_strike_on_approach(id, &goal, distance, range) {
                self.reset_native_swing(id, before.kind, changed);
                if let Some(entry) = self.combat.attackers.get_mut(&id) {
                    entry.in_reach_since = None;
                }
                return;
            }
        }
        if distance < min * min {
            self.stop_movement(index);
            self.reset_native_swing(id, before.kind, changed);
            // An enemy at its feet does not silence a weapon that chose him itself: it takes
            // another within reach of the shot. An ordered target stays.
            if autonomous
                && (now + u64::from(id.0)).is_multiple_of(self.config.ticks(4).max(1))
                && let Some(mut area) = self.acquisition_area(&before)
            {
                area.min = min;
                area.max = area.max.min(range);
                area.sight = area.sight.min(range);
                if let Some(target) = self.acquire_target(&area, BuildingTargets::Ordinary).target {
                    let origin = attacker.origin.unwrap_or(before.position);
                    self.begin_autonomous_attack(id, target, origin);
                }
            }
            return;
        }
        // A battery travels as one. In firing range each machine needs
        // its own firing arc, minimum range and projectile roll.
        if before.kind.is_siege()
            && before.kind != crate::UnitKind::Petard
            && self.ranks.count(id) > 0
        {
            self.deploy_file(id);
        }
        // A legal blow does not wait for a preferred point. Keep approaching
        // it while striking, so the front does not stop and wall off the rear.
        if !approaching_slot
            && (self.units[index].order.is_some() || before.moving || before.planning)
        {
            self.stop_movement(index);
        }
        let state = &mut self.units[index].state;
        match goal {
            Goal::Unit(target, _) => state.face_towards(target),
            Goal::Building(footprint) => state.face_footprint(footprint),
        }
        state.task = UnitTask::Attacking;
        if before.kind == crate::UnitKind::Trebuchet {
            // A packed Trebuchet must unpack in place before its first shot.
            self.set_trebuchet_packed(index, false);
            changed.push(id);
            return;
        }
        // A seat below a quarter is left standing: they occupy it instead.
        if self.hold_fire(before.player, attacker.target) {
            self.reset_native_swing(id, before.kind, changed);
            self.units[index].state.task = UnitTask::Idle;
            if self.units[index].state != before {
                changed.push(id);
            }
            return;
        }
        let ready = self.weapon_ready(index, changed);
        if !ready {
            self.combat.stats.attackers_waiting += 1;
        }
        let mut since = (attacker.target == original_target)
            .then_some(attacker.in_reach_since)
            .flatten()
            .or(Some(now));
        if ready {
            let period = self.attack_period_ticks(stats.attack_period_centiseconds);
            self.set_weapon_cooldown(index, u64::from(period));
            self.strike(id, attacker.target, stats, changed);
            if let Some(since) = since.take().filter(|&since| since != u64::MAX) {
                self.combat.stats.first_hits += 1;
                self.combat.stats.first_hit_wait_ticks += now - since;
            }
            since = Some(u64::MAX);
        }
        if let Some(entry) = self.combat.attackers.get_mut(&id) {
            // `u64::MAX` once the first blow in this reach is struck.
            entry.in_reach_since = since;
        }
        if let Some(&index) = self.lookup.get(&id)
            && self.units[index].state != before
        {
            changed.push(self.units[index].state.id);
        }
    }

    /// Stops the attack: the target is gone, unreachable or friendly.
    pub(crate) fn end_attack(&mut self, id: EntityId, changed: &mut Vec<EntityId>) {
        self.combat.crowds.remove(&id);
        self.halt_held(id);
        let ended = self.combat.attackers.remove(&id);
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        if self.units[index].state.hp > 0 {
            self.stop_movement(index);
            if ended.is_some_and(|a| a.origin.is_none() && a.resume.is_none())
                && self.move_queues.contains_key(&id)
            {
                self.combat.released.push(id);
            }
            if let Some(mut resume) = ended.and_then(|a| a.resume) {
                resume.empty = 0;
                self.combat.resuming.insert(id, resume);
            }
            let state = &mut self.units[index].state;
            state.attack_target = None;
            state.task = if state.carried.is_some() {
                UnitTask::Carrying
            } else {
                UnitTask::Idle
            };
        }
        changed.push(self.units[index].state.id);
    }

    fn strike(
        &mut self,
        attacker_id: EntityId,
        target: EntityId,
        stats: super::UnitCombat,
        changed: &mut Vec<EntityId>,
    ) {
        self.reveal_spy(attacker_id);
        let Some(&attacker_index) = self.lookup.get(&attacker_id) else {
            return;
        };
        let class_bonus = self.unit_damage_bonus(stats.kind, target);
        let bonus = class_bonus
            + self.tech_attack_bonus(
                stats.kind,
                self.units[attacker_index].state.player,
                target,
                class_bonus,
            );
        if stats.kind == crate::UnitKind::Monk {
            self.monk_strike(attacker_id, target, changed);
            return;
        }
        if stats.kind.is_demolition() {
            self.detonate(attacker_id, target, changed);
            return;
        }
        if stats.kind == crate::UnitKind::Petard {
            self.detonate_petard(attacker_id, target, stats.attack, changed);
            return;
        }
        let player = self.units[attacker_index].state.player;
        if self.unit_projectile(player, stats.kind).is_some() {
            self.launch_projectile(
                attacker_id,
                target,
                (stats.attack, bonus),
                super::ProjectileKind::Arrow,
                false,
            );
            return;
        }
        if let Some(shot) = super::dat_projectile(stats.kind) {
            self.launch_projectile(attacker_id, target, (stats.attack, bonus), shot.kind, false);
            return;
        }
        if stats.attack_kind == super::DamageKind::Pierce {
            let kind = if matches!(
                stats.kind,
                crate::UnitKind::Skirmisher | crate::UnitKind::EliteSkirmisher
            ) {
                super::ProjectileKind::Javelin
            } else {
                super::ProjectileKind::Arrow
            };
            self.launch_projectile(attacker_id, target, (stats.attack, bonus), kind, false);
            return;
        }
        self.resolve_unit_hit(
            (attacker_id, self.units[attacker_index].state.player),
            target,
            stats,
            bonus,
            changed,
        );
    }

    pub(super) fn finish_target_attack(
        &mut self,
        attacker: EntityId,
        target: EntityId,
        changed: &mut Vec<EntityId>,
    ) {
        if self
            .combat
            .attackers
            .get(&attacker)
            .is_some_and(|a| a.target == target)
        {
            self.end_attack(attacker, changed);
        }
    }
}
