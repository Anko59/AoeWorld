//! A field army changes colours in place. The body did not move, so keep
//! its collision, spacing, wildlife and chunk slots. Only the player counts
//! and ownership of the body, commands, sight and records change.
use super::*;
use crate::{UnitKind, UnitTask};

impl GameWorld {
    /// Leaves workers, ships, embarked passengers, officers and specialists
    /// to the ordinary handover, which also handles their offices and cargo.
    pub(super) fn inherit_field_army(
        &mut self,
        from: PlayerId,
        to: PlayerId,
        units: &mut Vec<EntityId>,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let orders = self.part_span("inherit_orders");
        let mut army = Vec::new();
        let mut eligible = [None; UnitKind::COUNT];
        units.retain(|&id| {
            let unit = &self.units[self.lookup[&id]].state;
            let soldier = eligible[unit.kind as usize].get_or_insert_with(|| {
                !unit.kind.is_naval()
                    && !unit.kind.is_trebuchet()
                    && self.unit_class(from, unit.kind).soldier_role().is_some()
                    && self.autonomous_kind(from, unit.kind)
                    && self.autonomous_kind(to, unit.kind)
            });
            if *soldier && !self.embarked(id) {
                army.push(id);
                false
            } else {
                true
            }
        });
        if army.is_empty() {
            return false;
        }

        // Dissolve the command before detaching its soldiers. In particular
        // never rebuild the same company once per departing member.
        for &id in units.iter() {
            if self.units[self.lookup[&id]].state.kind == UnitKind::Captain {
                self.forget_captain(id);
            }
        }
        self.leave_groups(&army);
        self.register_load_owner(to);
        self.waste.register_seat(to);
        let mut arrivals = aoe_map::FastMap::default();
        let mut census = [0_u32; UnitKind::COUNT];
        let now = self.statistics_tick();
        let raw = self.shares_sight_counts(from, to);
        let economy = self.player_economy(to);
        let mut radii = [None; UnitKind::COUNT];
        let mut retained = false;
        self.begin_vision_batch();
        for &id in &army {
            let index = self.lookup[&id];
            let stored = &self.units[index];
            let unit = stored.state;
            if unit.task != UnitTask::Idle
                || unit.moving
                || unit.planning
                || unit.auto_scout
                || stored.order.is_some()
                || stored.planner.is_some()
            {
                self.stop_unit_orders(index);
            } else {
                self.cancel_attack(id);
            }
            self.cancel_garrison_order(id);
            self.move_queues.remove(&id);
            self.forget_captain(id);
            self.combat.records.retire((id, from), false, now);
            self.combat.target_rounds.remove(&id);
            self.combat.sealed.remove(&id);
            self.collision_subscribers.memos.remove(&id);
            self.collision_subscribers.errors.remove(&id);

            let number = self.ranks.count(id);
            if number > 0 {
                let file = self.ranks.take(id);
                for soldier in &file {
                    self.forget_captain(soldier.id);
                }
                self.ranks.put(id, file);
            }
            census[unit.kind as usize] += number + 1;
        }
        drop(orders);
        let owners = self.part_span("inherit_owners");
        self.units.change_owners(from, to, &army);
        for &id in &army {
            let index = self.lookup[&id];
            let stored = &mut self.units[index];
            reset_conquered_unit(&mut stored.state, to);
            stored.stance_ordered = false;
            stored.next_hit_tick = 0;
            stored.last_movement_error = None;
            stored.unreachable_memo = None;
            let state = stored.state;
            let chunk = stored.bucket;
            *arrivals.entry(chunk).or_insert(0_u32) += 1;
            self.lookup.insert(id, index, to);
            self.collisions
                .observe_owner(id, to, state.position.tile_floor());
            self.waste.end_march(id);
            if state.hp < state.max_hp || self.ranks.injured(id) {
                self.note_wounded(to, id);
            }
            self.management_tile_changed(id);
            let radius = radii[state.kind as usize].get_or_insert_with(|| {
                self.unit_observer_with(&state, economy)
                    .map(|observer| observer.2)
            });
            if raw && radius.is_some_and(|los| self.keep_army_disc(id, to, los)) {
                retained = true;
            } else {
                self.update_unit_vision(id);
            }
        }
        drop(owners);
        let _watches = self.part_span("inherit_watches");
        for kind in UnitKind::CODES {
            let n = census[kind as usize];
            if n > 0 {
                self.change_unit_census(from, Some(kind), None, n);
                self.change_unit_census(to, None, Some(kind), n);
            }
        }
        let mut arrivals: Vec<_> = arrivals.into_iter().collect();
        arrivals.sort_unstable_by_key(|&(chunk, _)| chunk);
        for &(chunk, count) in &arrivals {
            self.chunks.presence.transfer(chunk, from, to, count);
        }
        // Sight gains and changed owners must consult the same bucket census.
        self.flush_vision_batch();
        let awake = self.transfer_watches(from, to, &army);
        for (chunk, _) in arrivals {
            self.wake_chunk_for(chunk, to);
            self.wake_formations_by_arrival(chunk, to);
        }
        for id in awake {
            self.sleep_new_seeker(id);
        }
        changed.extend(army);
        retained
    }
}
