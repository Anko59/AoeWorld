//! Keep a committed leg while it still takes a fighter into reach.
use super::{Attacker, GameWorld, Goal, stale_approach};
use aoe_core::{EntityId, PlayerId, WorldPosition};

impl GameWorld {
    /// A unit or animal can start moving at any moment. Only a fixed
    /// building can safely wait longer between route checks.
    pub(in crate::game_world) fn approach_period(
        &self,
        player: PlayerId,
        from: WorldPosition,
        goal: Goal,
    ) -> u64 {
        let step = self.repath_ticks().max(1);
        if matches!(goal, Goal::Building(_))
            && !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&player)
            && !self.watched_tile(from.tile_floor())
        {
            3 * step
        } else {
            step
        }
    }

    pub(super) fn approach(
        &mut self,
        id: EntityId,
        index: usize,
        mut attacker: Attacker,
        mut goal: Goal,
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
            let turned = self.turn_to_reachable_enemy(index, attacker, changed);
            if turned.target != attacker.target
                && let Some(other) = self.attack_order_goal(turned.target, before.player, true)
            {
                (attacker, goal) = (turned, other);
            }
            let interval = self.approach_period(before.player, before.position, goal);
            // A passing column can leave reach during an extra half second.
            // Keep the first deadline as well as later ones for a chase.
            // Only spread the longer searches for fixed, unseen buildings.
            let step = self.repath_ticks().max(1);
            let next_repath = if interval == step {
                now.saturating_add(step)
            } else {
                let phase = (u64::from(id.0.wrapping_mul(2654435761)) * step) >> 32;
                let earliest = now.saturating_add(interval - step / 2);
                earliest.saturating_add((phase + step - earliest % step) % step)
            };
            if let Some(entry) = self.combat.attackers.get_mut(&id) {
                entry.repath_tick = next_repath;
            }
            let centre = goal.centre().tile_floor();
            let from = self.units[index].state.position.tile_floor();
            let reusable = attacker.far.filter(|far| {
                far.centre == centre
                    && i64::from((from.x - centre.x).abs().max((from.y - centre.y).abs()))
                        > super::super::approach::FAR_REUSE_TILES
            });
            let counts_as_far = attacker.far.is_some()
                || i64::from((from.x - centre.x).abs().max((from.y - centre.y).abs()))
                    > super::super::approach::FAR_REUSE_TILES;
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
                    .map(|destination| super::super::approach::FarAttack {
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
            if destination.is_none_or(|at| stale_approach(order, at, here)) {
                self.combat.planned_issue = self
                    .combat
                    .planned_routes
                    .remove(&id)
                    .filter(|&(at, _)| Some(at) == destination)
                    .map(|(_, plan)| plan);
                self.repath_attacker(id, destination, changed);
                self.combat.planned_issue = None;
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
        // A new approach to the same fight must leave the player's march and
        // the legs queued behind an ordered attack intact.
        let queue = (self.ordered_attack(id) || self.offensive_resume(id).is_some())
            .then(|| self.move_queues.remove(&id))
            .flatten();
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
}
