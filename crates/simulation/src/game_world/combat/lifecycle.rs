//! Death, removal and building destruction.
use crate::game_world::match_statistics::Death;
use crate::{GameWorld, UnitTask};
use aoe_core::{EntityId, Tick};

/// What befell an entity in the last ten seconds, and the other one in it.
#[derive(Debug, Default)]
pub(super) struct Recent(Vec<(Tick, EntityId, EntityId)>);

impl Recent {
    fn note(&mut self, (now, hz): (Tick, u32), id: EntityId, other: EntityId) {
        self.0.retain(|(at, ..)| at.0 + 10 * u64::from(hz) >= now.0);
        self.0.push((now, id, other));
    }

    fn of(&self, id: EntityId) -> Option<EntityId> {
        let found = self.0.iter().find(|entry| entry.1 == id);
        found.map(|entry| entry.2)
    }
}

impl GameWorld {
    /// A move, gather or stop order replaces any attack order, and with it an
    /// attack-move member's pending way back to its slot.
    pub(crate) fn cancel_attack(&mut self, id: EntityId) {
        self.clear_scalar_march(id);
        self.cancel_patrol(id);
        self.combat.resuming.remove(&id);
        self.halt_held(id);
        if !self.combat.crowds.is_empty() {
            self.combat.crowds.remove(&id);
        }
        if self.combat.attackers.remove(&id).is_some()
            && let Some(&index) = self.lookup.get(&id)
        {
            self.units[index].state.attack_target = None;
            if self.units[index].order.is_some() {
                self.index_destination(id);
            }
        }
    }

    pub(crate) fn clear_scalar_march(&mut self, id: EntityId) {
        if self.combat.scalar_marches.remove(&id)
            && self
                .unit(id)
                .is_some_and(|u| u.kind == crate::UnitKind::Villager)
        {
            self.combat.seekers.remove(&id);
            self.combat.quiet.leave(id);
        }
    }

    /// Cancel an owned actor's orders at its exact authoritative position.
    pub fn issue_stop(
        &mut self,
        player: aoe_core::PlayerId,
        id: EntityId,
    ) -> Result<(), crate::EconomyError> {
        self.stop_actor(player, id, true)
    }

    pub(in crate::game_world) fn stop_actor(
        &mut self,
        player: aoe_core::PlayerId,
        id: EntityId,
        stop_column: bool,
    ) -> Result<(), crate::EconomyError> {
        if self.animal(id).is_some() {
            return self.stop_sheep(player, id);
        }
        let index = *self
            .lookup
            .get(&id)
            .ok_or(crate::EconomyError::UnknownEntity)?;
        let unit = self.units[index].state;
        if unit.hp == 0 || self.embarked(id) {
            return Err(crate::EconomyError::InvalidTarget);
        }
        if unit.player != player {
            return Err(crate::EconomyError::NotOwner);
        }
        if self.is_deserter(id) {
            return Ok(());
        }
        if stop_column && unit.kind == crate::UnitKind::Captain {
            self.hold_delegated_captain(id);
        }
        self.interrupt_ride(index);
        self.demand_cancelled(id);
        if unit.kind.is_naval() {
            self.navy_player_override(id);
        }
        self.stop_unit_orders(index);
        self.move_queues.remove(&id);
        if unit.kind == crate::UnitKind::Captain {
            self.stop_captain(id);
        } else if stop_column && unit.kind == crate::UnitKind::General {
            self.stop_general(player, id);
        }
        Ok(())
    }

    /// Release each touched formation once, then stop the selected actors.
    pub fn issue_stop_selection(
        &mut self,
        player: aoe_core::PlayerId,
        ids: &[EntityId],
    ) -> Result<(), crate::EconomyError> {
        let ids = self.captain_selection(ids);
        let members: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&id| {
                self.unit(id)
                    .is_some_and(|u| u.player == player && u.hp > 0)
                    && !self.embarked(id)
                    && self.units[self.lookup[&id]].formation.is_some()
            })
            .collect();
        for &id in &members {
            self.demand_cancelled(id);
        }
        self.leave_groups(&members);
        let mut result = Err(crate::EconomyError::UnknownEntity);
        for (i, &id) in ids.iter().enumerate() {
            let stopped = self.issue_stop(player, id);
            if i == 0 || stopped.is_ok() {
                result = stopped;
            }
        }
        result
    }

    /// Delete owned units and buildings. A unit dies through `kill_unit`, a
    /// complete building is destroyed through `destroy_building` (occupants are
    /// ejected) and a foundation is cancelled with its refund. Any unknown,
    /// foreign or repeated id refuses the whole order before anything changes.
    pub fn issue_delete(
        &mut self,
        player: aoe_core::PlayerId,
        ids: &[EntityId],
    ) -> Result<(), crate::EconomyError> {
        if ids.is_empty() || ids.len() > aoe_core::MAX_FORMATION_MEMBERS {
            return Err(crate::EconomyError::OrderTooLarge);
        }
        let mut sorted = ids.to_vec();
        sorted.sort_unstable();
        if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(crate::EconomyError::OrderTooLarge);
        }
        // A deserter takes no order: nobody cashes him in. The rest go.
        sorted.retain(|&id| !self.is_deserter(id));
        if sorted.is_empty() {
            return Err(crate::EconomyError::InvalidTarget);
        }
        for &id in &sorted {
            if let Some(unit) = self.unit(id) {
                if unit.player != player {
                    return Err(crate::EconomyError::NotOwner);
                }
                if unit.hp == 0 || self.embarked(id) || self.protected_unit(&unit) {
                    return Err(crate::EconomyError::InvalidTarget);
                }
            } else if let Some(building) = self.economy.buildings.get(&id) {
                if building.player != player {
                    return Err(crate::EconomyError::NotOwner);
                }
                if self.protected_seat(building) {
                    return Err(crate::EconomyError::InvalidTarget);
                }
            } else {
                return Err(crate::EconomyError::UnknownEntity);
            }
        }
        if self.deletes_last_seat(player, &sorted) {
            return Err(crate::EconomyError::InvalidTarget);
        }
        // Each group is rewritten once, not again for every member that dies.
        // A soldier with a file reads its group when the file opens, and the
        // garrison of a falling building looks for ground no marcher is bound
        // for: such a selection still leaves one by one.
        if sorted
            .iter()
            .all(|id| self.lookup.contains_key(id) && self.ranks.count(*id) == 0)
        {
            self.leave_groups(&sorted);
        }
        for id in sorted {
            if let Some(&index) = self.lookup.get(&id) {
                self.kill_unit_with_cause(index, Death::Voluntary);
            } else if self
                .economy
                .buildings
                .get(&id)
                .is_some_and(|building| building.is_complete())
            {
                self.route_metrics.buildings_pulled_down += 1;
                self.destroy_building(id);
            } else {
                self.issue_cancel_construction(player, id)?;
            }
        }
        Ok(())
    }

    /// Infallible cancellation after the command has validated its actors.
    pub(crate) fn stop_unit_orders(&mut self, index: usize) {
        let unit = self.units[index].state;
        let id = unit.id;
        self.cancel_transport_journey(id);
        self.cancel_auto_scout(id);
        self.stop_movement(index);
        self.active_movers.remove(id);
        self.stop_gathering(id);
        self.cancel_attack(id);
        if unit.kind == crate::UnitKind::Monk {
            self.cancel_relic_order(id);
        }
        self.economy.builders.remove(&id);
        self.set_movement_error(index, None);
        self.units[index].state.task = if unit.carried.is_some() {
            UnitTask::Carrying
        } else {
            UnitTask::Idle
        };
    }

    /// Drops the unit's route and order without touching its task.
    pub(crate) fn stop_movement(&mut self, index: usize) {
        self.units[index].obstruction = None;
        let id = self.units[index].state.id;
        self.rides.forget(id);
        self.economy.commuting.remove(&id);
        self.leave_group(id);
        self.combat.quiet.wake(id);
        self.combat.healing.wake(id);
        self.economy.gatherers.wake_walking(id);
        self.destinations.remove(id);
        self.clear_planner(index);
        let unit = &mut self.units[index];
        unit.order = None;
        unit.route.clear();
        unit.state.moving = false;
        unit.state.planning = false;
        self.refresh_spacing_order(id);
    }

    /// Population is freed now; native death playback precedes thirty seconds of corpse decay.
    pub(crate) fn kill_unit(&mut self, index: usize) {
        self.kill_unit_with_cause(index, Death::Unattributed);
    }

    pub(in crate::game_world) fn kill_unit_with_cause(&mut self, index: usize, cause: Death) {
        // He dies where he has walked to.
        self.halt_held(self.units[index].state.id);
        let unit = self.units[index].state;
        self.deploy_file(unit.id);
        if unit.kind == crate::UnitKind::Monk {
            self.drop_monks_relic(unit);
        }
        if unit.kind.is_trebuchet() {
            self.combat.trebuchets_transforming.remove(&unit.id);
        }
        let deserter = self.economy.deserters.remove(&unit.id);
        if unit.death_tick.is_none() {
            self.record_unit_outcome(unit.id, unit.player, unit.kind, cause);
            let manager = !matches!(cause, Death::Voluntary)
                && self.alert_manager_killed(
                    unit.id,
                    unit.player,
                    unit.kind,
                    unit.position.tile_floor(),
                );
            if unit.kind == crate::UnitKind::King || manager {
                self.officer_fell(unit, cause);
            }
            self.credit_death_refund(unit);
            self.forget_foundation_worker(unit);
            if unit.kind == crate::UnitKind::Villager {
                self.record_office_loss(unit.id);
                self.economy.navy.crossings.take(unit.id);
            }
            // The corpse stays in its bucket but no longer counts as present.
            if !deserter {
                self.change_unit_census(unit.player, Some(unit.kind), None, 1);
                let bucket = self.units[index].bucket;
                self.chunks.presence.remove(bucket, unit.player);
            }
            if unit.kind.is_fire_line()
                && self.has_ability(
                    unit.player,
                    crate::Tech::Incendiaries,
                    Some(unit.kind),
                    None,
                )
            {
                self.combat.records.launch((unit.id, unit.player));
                self.combat
                    .blasts
                    .push((unit.id, unit.player, unit.position));
            }
            self.combat
                .records
                .retire((unit.id, unit.player), true, self.statistics_tick());
        }
        self.cancel_auto_scout(self.units[index].state.id);
        self.stop_movement(index);
        let id = self.units[index].state.id;
        // Death cancels player destinations even during an automatic phase.
        self.move_queues.remove(&id);
        let player = self.units[index].state.player;
        self.combat.hp_quarters[id.0 as usize] = 0;
        self.deactivate_vassal(id);
        self.forget_vassal_unit(id);
        self.forget_steward(id);
        self.unseat_governor(id);
        if unit.kind == crate::UnitKind::Captain {
            self.lose_captain(unit);
        }
        self.forget_captain(id);
        self.forget_abbot(id);
        self.forget_ranger(id);
        self.forget_spy(id);
        if unit.kind.is_naval() {
            self.forget_navy_holder(id);
        }
        self.forget_order_demand(id);
        self.sink_cargo(id, cause.cargo());
        let death_hunt = self
            .hunting_target(id)
            .and_then(|target| self.animal(target))
            .map(|a| a.kind);
        let state = &mut self.units[index].state;
        state.hp = 0;
        state.holds_relic = false;
        state.death_tick = Some(self.tick);
        state.death_hunt = death_hunt;
        state.task = UnitTask::Dying;
        state.attack_target = None;
        let at = state.position;
        self.track_unit_death(id, at);
        self.update_observer(id, None);
        self.combat.attackers.remove(&id);
        self.combat.healers.remove(&id);
        self.combat.healing.remove(id);
        self.combat.seekers.remove(&id);
        self.combat.quiet.leave(id);
        self.combat.target_rounds.remove(&id);
        self.combat.sealed.remove(&id);
        self.combat.crowds.remove(&id);
        self.stop_gathering(id);
        self.cancel_hunt(id);
        self.economy.builders.remove(&id);
        if unit.kind != crate::UnitKind::King
            && !deserter
            && let Some(economy) = self.economy.players.get_mut(&player)
        {
            economy.population_used = economy.population_used.saturating_sub(1);
        }
        self.wake_player_training(player);
        let die_millis = self.death_duration(player, self.units[index].state.kind);
        let die_ticks = (u64::from(self.config.tick_hz) * die_millis).div_ceil(1000);
        let due = self.tick.0.saturating_add(
            die_ticks + u64::from(self.config.tick_hz) * u64::from(super::CORPSE_SECONDS),
        );
        self.combat.dying.insert((due, id));
    }

    /// Removes a unit from every index. Its slot is filled by the last unit.
    pub(crate) fn remove_unit(&mut self, id: EntityId) {
        if let Some(unit) = self.unit(id).filter(|u| u.hp > 0) {
            // Conversion and handover retire a live identity. A temporary
            // detach (for example boarding) must keep its company instead.
            self.forget_captain(id);
            self.combat
                .records
                .retire((id, unit.player), false, self.statistics_tick());
        }
        self.detach_map_unit(id);
    }

    pub(in crate::game_world) fn detach_map_unit(&mut self, id: EntityId) {
        self.deploy_file(id);
        self.clear_scalar_march(id);
        self.cancel_patrol(id);
        self.combat.trebuchets_transforming.remove(&id);
        // A dozing job of a removed worker is dropped by its next visit.
        self.wake_gatherer(id);
        self.forget_vassal_unit(id);
        self.forget_steward_worker(id);
        self.stop_stray_clock(id);
        self.stop_captain(id);
        self.economy.embarked.remove(&id);
        self.cancel_auto_scout(id);
        self.leave_group(id);
        self.destinations.remove(id);
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let unit = self.units[index].state;
        self.forget_foundation_worker(unit);
        if unit.kind.is_naval() && unit.hp > 0 {
            self.forget_navy_holder(id);
        }
        if unit.kind == crate::UnitKind::Monk {
            self.drop_monks_relic(unit);
        }
        let deserter = self.economy.deserters.remove(&id);
        if unit.hp > 0 && !deserter {
            self.change_unit_census(unit.player, Some(unit.kind), None, 1);
        }
        self.clear_planner(index);
        let at = self.units[index].state.position;
        self.untrack_unit_at(id, at);
        let bucket = self.units[index].bucket;
        self.combat.quiet.wake(id);
        let slot = self.units[index].bucket_slot;
        let owner = self.units[index].living_owner();
        let displaced = self.chunks.swap_remove(bucket, slot, owner);
        if let Some(displaced_index) = displaced.and_then(|id| self.lookup.get(&id).copied()) {
            self.units[displaced_index].bucket_slot = slot;
        }
        self.active_movers.remove(id);
        self.rides.forget(id);
        self.combat.attackers.remove(&id);
        self.combat.healers.remove(&id);
        self.combat.healing.remove(id);
        self.combat.seekers.remove(&id);
        self.combat.quiet.leave(id);
        self.combat.target_rounds.remove(&id);
        self.combat.sealed.remove(&id);
        self.combat.crowds.remove(&id);
        self.stop_gathering(id);
        self.economy.builders.remove(&id);
        self.collision_subscribers.errors.remove(&id);
        self.collision_subscribers.memos.remove(&id);
        self.lookup.remove(&id);
        self.update_observer(id, None);
        self.waste.remove(id);
        self.units.swap_remove(index);
        if let Some(moved) = self.units.get(index) {
            self.lookup
                .insert(moved.state.id, index, moved.state.player);
            self.collisions.reindex(moved.state.id, index);
        }
    }

    pub(super) fn note_razed(&mut self, building: EntityId, attacker: EntityId) {
        let clock = (self.tick, self.config.tick_hz);
        self.combat.razed.note(clock, building, attacker);
    }

    pub(super) fn note_converted(&mut self, new: EntityId, old: EntityId) {
        let clock = (self.tick, self.config.tick_hz);
        self.combat.converted.note(clock, new, old);
    }

    /// Who razed this building, told for ten seconds; nobody razed one that was
    /// deleted, given up or captured.
    pub fn razed_by(&self, building: EntityId) -> Option<EntityId> {
        self.combat.razed.of(building)
    }

    /// The identity a unit or building had before a Monk won it over, told for
    /// ten seconds.
    pub fn converted_from(&self, id: EntityId) -> Option<EntityId> {
        self.combat.converted.of(id)
    }

    /// A building at 0 HP disappears; its tiles become walkable and the
    /// population it supported goes away. Queued training is lost unrefunded.
    pub(crate) fn destroy_building(&mut self, id: EntityId) {
        self.halt_held_at(id);
        self.remove_building(id);
    }
}
