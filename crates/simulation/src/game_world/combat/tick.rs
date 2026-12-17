//! Per-tick attack resolution for units that hold an attack order.
use super::{Attacker, unit_combat};
use crate::{GameWorld, UnitTask};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, TileRect, WorldPosition};

#[cfg(test)]
mod tests;

/// Replay-only spans around the stages of the combat phase, one each per tick.
pub const COMBAT_SPANS: [&str; 3] = ["combat_acquisition", "combat_prefetch", "combat_attackers"];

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

impl GameWorld {
    pub(crate) fn advance_combat(&mut self, changed: &mut Vec<EntityId>) {
        self.combat.stats = Default::default();
        let (rehomed, woken) = self.combat.quiet.take_rehomed();
        self.combat.stats.roaming_rehomed = rehomed;
        self.combat.stats.roaming_woken = woken;
        self.combat.contacts.open();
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
        let ids = self
            .combat
            .attackers
            .keys()
            .copied()
            .filter(|&id| !self.combat.held.holds(id) && !self.field_approach_waiting(id))
            .collect::<Vec<_>>();
        let span = self.combat_span("combat_prefetch");
        self.prefetch_attack_searches(&ids, now);
        drop(span);
        let span = self.combat_span("combat_attackers");
        for id in ids {
            self.step_attacker(id, now, changed);
        }
        drop(span);
        self.combat.prefetched.clear();
        self.advance_towers(changed);
        self.run_incendiary_blasts(changed);
        self.answer_ally_attacks(changed);
        self.advance_healing(changed);
        self.advance_regeneration(changed);
        self.combat.contacts.close();
    }

    /// One span per combat stage and tick: a clock read per unit would
    /// cost more than the work it measures.
    fn combat_span(&self, name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        self.planning_probe
            .as_ref()
            .and_then(|probe| probe.movement_span(name))
    }

    fn step_attacker(&mut self, id: EntityId, now: u64, changed: &mut Vec<EntityId>) {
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
        let stats = self.unit_state_stats(&source);
        let original_target = attacker.target;
        let attacker = self.refresh_contact_target(index, attacker, original_goal, &stats, changed);
        let before = self.units[index].state;
        self.combat.stats.attackers += 1;
        let goal = if attacker.target == original_target {
            original_goal
        } else {
            self.attack_order_goal(attacker.target, before.player, autonomous)
        };
        let Some(goal) = goal else {
            self.end_attack(id, changed);
            // An attack-move member keeps its continuation; only a
            // free-standing fighter picks on through ordinary acquisition.
            if attacker.resume.is_none() {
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
            || (before.kind.is_imported()
                && self
                    .imported_unit_stats(before.player, before.kind)
                    .is_some_and(|row| row.projectile.is_some()))
            || before.kind.is_artillery()
            || before.kind.is_cannon_ship())
            && !self.firing_target_visible(before.player, id, attacker.target)
        {
            self.end_attack(id, changed);
            return;
        }
        let (min, range) = self.native_attack_ranges(before.player, &stats);
        let distance = goal.distance_squared(before.position);
        // Outside reach this branch must approach regardless of endpoint space.
        let approaching_slot = distance <= range * range
            && !self.shares_building_contact(&before, &goal)
            && self.approaching_melee_slot(index);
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
            return;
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
            self.strike(id, attacker.target, changed);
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

    fn approach(
        &mut self,
        id: EntityId,
        index: usize,
        attacker: Attacker,
        goal: Goal,
        now: u64,
        changed: &mut Vec<EntityId>,
    ) {
        let before = self.units[index].state;
        // An approach is not a stationary swing, including route and
        // search-budget waits. Preserve the attack job/target for retry.
        self.mark_attack_approach(index);
        let order = self.units[index].order;
        if order.is_none() && self.units[index].last_movement_error.is_some() {
            if self.breach_toward(id, attacker.target, &goal, false) {
                changed.push(id);
            } else {
                self.end_attack(id, changed);
            }
            return;
        }
        // The firing-position search runs only when the repath timer expires,
        // and never while the current route is still being searched: a new
        // order would restart that search, and a chase whose search needs
        // longer than the repath interval would never move at all.
        if now >= attacker.repath_tick && !self.waiting_for_route(index) {
            let next_repath = now.saturating_add(self.repath_ticks());
            if let Some(entry) = self.combat.attackers.get_mut(&id) {
                entry.repath_tick = next_repath;
            }
            let centre = goal.centre().tile_floor();
            let from = self.units[index].state.position.tile_floor();
            let reusable = attacker.far.filter(|far| {
                far.centre == centre
                    && i64::from((from.x - centre.x).abs().max((from.y - centre.y).abs()))
                        > super::approach::FAR_REUSE_TILES
            });
            let counts_as_far = attacker.far.is_some()
                || i64::from((from.x - centre.x).abs().max((from.y - centre.y).abs()))
                    > super::approach::FAR_REUSE_TILES;
            // Ranged firing points remain useful across target tiles. Melee
            // contacts keep their target-tile and free-slot rules: those
            // positions also determine how the crowd makes room at the front.
            let retained = order.filter(|o| {
                !counts_as_far
                    && self.retains_attack_destination(before, attacker, goal, o.destination)
            });
            let destination = if let Some(order) = retained {
                Some(order.destination)
            } else if let Some(far) = reusable {
                Some(far.destination)
            } else {
                let search = self.attack_search(id, &goal).ok();
                let wait = search.as_ref().and_then(|s| s.wait);
                if self.gives_up_ringed_target(id, &attacker, goal, wait, order.is_none()) {
                    self.end_attack(id, changed);
                    return;
                }
                if wait.is_some() {
                    // Preserve the order and job. Crowding is not proof
                    // that the target is unreachable.
                    if self.units[index].state != before {
                        changed.push(id);
                    }
                    return;
                }
                // Reuse the firing search's route cost and reachability.
                if search.as_ref().is_none_or(|s| s.may_need_breach())
                    && self.breach_toward(
                        id,
                        attacker.target,
                        &goal,
                        search.as_ref().is_some_and(|s| s.may_have_short_detour()),
                    )
                {
                    changed.push(id);
                    return;
                }
                let far = search
                    .as_ref()
                    .filter(|search| search.far)
                    .and_then(|search| search.destination)
                    .map(|destination| super::approach::FarAttack {
                        centre,
                        destination,
                    });
                if let Some(entry) = self.combat.attackers.get_mut(&id) {
                    entry.far = far;
                    entry.goal_tile = Some(centre);
                }
                search.and_then(|search| search.destination)
            };
            // A far chase follows its target loosely: it is re-planned once
            // the target has moved more than a quarter of the remaining way.
            // Re-planning every attacker each second toward a target a few
            // tiles off was most of the route demand of a 99-AI match.
            let here = self.units[index].state.position.tile_floor();
            let stale = match (order, destination) {
                (None, _) => true,
                (Some(order), Some(at)) => {
                    let to = at.tile_floor();
                    let moved = (order.target_tile.x - to.x)
                        .abs()
                        .max((order.target_tile.y - to.y).abs());
                    let remaining = (here.x - to.x).abs().max((here.y - to.y).abs());
                    moved > (remaining / 4).max(0)
                        || (remaining <= 4
                            && super::super::movement_step::slots::squared(order.destination, at)
                                > 128 * 128)
                }
                (Some(_), None) => true,
            };
            if stale {
                self.repath_attacker(id, destination, now, changed);
                if !self.combat.attackers.contains_key(&id) {
                    return;
                }
            }
        }
        self.mark_attack_approach(index);
        if now < attacker.repath_tick {
            self.combat.stats.attackers_waiting += 1;
        }
        if self.units[index].state != before {
            changed.push(self.units[index].state.id);
        }
    }

    fn repath_attacker(
        &mut self,
        id: EntityId,
        destination: Option<WorldPosition>,
        now: u64,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(at) = destination else {
            self.end_attack(id, changed);
            return;
        };
        #[cfg(test)]
        {
            self.combat.repaths += 1;
        }
        let repath = now.saturating_add(self.repath_ticks());
        // A new approach to the same fight must leave the player's march intact.
        let queue = self.combat.attackers.get_mut(&id).and_then(|entry| {
            entry.repath_tick = repath;
            entry.resume.and_then(|_| self.move_queues.remove(&id))
        });
        let result = self.issue_task_move(id, at);
        if let Some(queue) = queue {
            self.move_queues.insert(id, queue);
        }
        if matches!(
            result,
            Err(crate::GameWorldError::Unreachable | crate::GameWorldError::InvalidPosition)
        ) {
            self.end_attack(id, changed);
        }
    }

    /// Stops the attack: the target is gone, unreachable or friendly.
    pub(crate) fn end_attack(&mut self, id: EntityId, changed: &mut Vec<EntityId>) {
        self.combat.crowds.remove(&id);
        let ended = self.combat.attackers.remove(&id);
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        if self.units[index].state.hp > 0 {
            self.stop_movement(index);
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

    fn strike(&mut self, attacker_id: EntityId, target: EntityId, changed: &mut Vec<EntityId>) {
        self.reveal_spy(attacker_id);
        let Some(&attacker_index) = self.lookup.get(&attacker_id) else {
            return;
        };
        let stats = self
            .unit_stats(attacker_id)
            .unwrap_or(*unit_combat(self.units[attacker_index].state.kind));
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
        if stats.kind.is_imported()
            && self
                .imported_unit_stats(player, stats.kind)
                .is_some_and(|row| row.projectile.is_some())
        {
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
