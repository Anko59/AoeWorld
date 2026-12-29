//! Manage claims when a worker switches jobs or takes a player order.
use super::super::*;

impl GameWorld {
    pub(crate) fn player_override(&mut self, id: EntityId) {
        self.vassal_player_override(id);
        if !self.economy.stewards.automatic {
            self.economy.stewards.transfers.remove(&id);
            if self.economy.stewards.controlled.contains_key(&id) {
                self.economy.stewards.manual.insert(id);
            }
            self.forget_steward_refusals(id);
            self.release_steward_worker(id);
        }
    }
    /// The workers their owner took from a Steward, for a save. One that a
    /// Steward sent to another domain is on its way, not taken.
    pub(crate) fn workers_by_hand(&self) -> Vec<EntityId> {
        let offices = &self.economy.stewards;
        let taken = offices.manual.iter().copied();
        taken
            .filter(|id| !offices.transfers.contains_key(id))
            .collect()
    }
    /// After a load. The jobs put back before this can have claimed them.
    pub(crate) fn restore_workers_by_hand(&mut self, taken: &[EntityId]) {
        for &id in taken {
            self.release_steward_worker(id);
            self.economy.stewards.manual.insert(id);
        }
    }
    pub(crate) fn forget_steward_worker(&mut self, id: EntityId) {
        self.economy.stewards.transfers.remove(&id);
        self.economy.stewards.relocated.remove(&id);
        self.economy.stewards.manual.remove(&id);
        self.forget_steward_refusals(id);
        self.release_steward_worker(id);
    }
    pub(in crate::game_world::economy::steward) fn release_steward_worker(&mut self, id: EntityId) {
        if let Some((steward, _)) = self.economy.stewards.controlled.remove(&id) {
            if self.economy.stewards.refusal_owners.get(&id) == Some(&steward) {
                self.forget_steward_refusals(id);
            }
            if let Some(home) = self.economy.steward_homes.get_mut(&steward) {
                home.workers.remove(&id);
                home.assigned_at.remove(&id);
                home.held_jobs.remove(&id);
                home.stalls.remove(&id);
                home.navy.ships.remove(&id);
                home.resources.forget_worker(id);
            }
        }
    }
    pub(in crate::game_world::economy) fn claim_steward_worker(
        &mut self,
        steward: EntityId,
        worker: EntityId,
        kind: ResourceKind,
    ) {
        self.claim_steward(steward, worker, kind, false);
    }
    /// A transfer's arrival is claimed even above the owner's cap.
    pub(in crate::game_world::economy) fn claim_steward_arrival(
        &mut self,
        steward: EntityId,
        worker: EntityId,
        kind: ResourceKind,
    ) {
        self.claim_steward(steward, worker, kind, true);
    }
    pub(in crate::game_world::economy::steward) fn claim_steward(
        &mut self,
        steward: EntityId,
        worker: EntityId,
        kind: ResourceKind,
        over_cap: bool,
    ) {
        self.economy.stewards.transfers.remove(&worker);
        if self
            .economy
            .stewards
            .controlled
            .get(&worker)
            .is_some_and(|(owner, _)| *owner != steward)
        {
            self.release_steward_worker(worker);
        }
        if self
            .economy
            .stewards
            .refusal_owners
            .get(&worker)
            .is_some_and(|owner| *owner != steward)
        {
            self.forget_steward_refusals(worker);
        }
        let ship = self
            .unit(worker)
            .is_some_and(|u| u.kind == UnitKind::FishingShip);
        if let Some(home) = self.economy.steward_homes.get_mut(&steward) {
            if ship {
                home.navy.ships.insert(worker);
            } else {
                if !over_cap && !home.workers.contains(&worker) && home.workers.len() >= home.cap()
                {
                    return;
                }
                home.workers.insert(worker);
            }
            home.assigned_at.insert(worker, self.tick.0);
            self.economy
                .stewards
                .controlled
                .insert(worker, (steward, kind));
        }
    }
    /// Restrict autonomous replacement resources and drop-offs to the domain.
    pub(crate) fn managed_target_allowed(&self, worker: EntityId, at: WorldPosition) -> bool {
        self.managed_targets(worker)(at)
    }

    /// The controller and worker are fixed while ranking nearby resources.
    pub(in crate::game_world::economy) fn managed_targets(
        &self,
        worker: EntityId,
    ) -> impl Fn(WorldPosition) -> bool + '_ {
        let home = self
            .steward_controller(worker)
            .or(self.economy.stewards.ordering)
            .and_then(|v| self.economy.steward_homes.get(&v));
        let unit = home.and_then(|_| self.unit(worker));
        move |at| {
            home.is_none_or(|h| {
                unit.is_some_and(|u| {
                    u.player == h.player
                        && match u.kind {
                            UnitKind::FishingShip => h.owns_water(at),
                            UnitKind::Villager => {
                                h.owns(at)
                                    && h.connects_tile(u.position.tile_floor(), at.tile_floor())
                            }
                            _ => h.owns(at),
                        }
                })
            })
        }
    }

    /// Latest explanation of what this Steward's domain is doing.
    pub fn steward_status(&self, id: EntityId) -> Option<StewardStatus> {
        self.economy
            .steward_homes
            .get(&id)
            .filter(|_| self.economy.stewards.active.contains(&id))
            .map(|h| h.status)
    }
}
