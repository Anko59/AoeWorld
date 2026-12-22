//! Manage claims when a worker switches jobs or takes a player order.
use super::super::*;

impl GameWorld {
    pub(crate) fn player_override(&mut self, id: EntityId) {
        if !self.economy.stewards.automatic {
            self.vassal_player_override(id);
            self.economy.stewards.transfers.remove(&id);
            if self.economy.stewards.controlled.contains_key(&id) {
                self.economy.stewards.manual.insert(id);
            }
            self.forget_steward_refusals(id);
            self.release_steward_worker(id);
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
        self.steward_controller(worker)
            .or(self.economy.stewards.ordering)
            .and_then(|v| self.economy.steward_homes.get(&v))
            .is_none_or(|h| {
                self.unit(worker).is_some_and(|u| {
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
    /// Latest explanation of what this Steward's domain is doing.
    pub fn steward_status(&self, id: EntityId) -> Option<StewardStatus> {
        self.economy
            .steward_homes
            .get(&id)
            .filter(|_| self.economy.stewards.active.contains(&id))
            .map(|h| h.status)
    }
}
