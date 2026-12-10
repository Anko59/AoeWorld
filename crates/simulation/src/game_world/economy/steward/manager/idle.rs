use super::*;
use crate::STEWARD_RULES;

impl GameWorld {
    #[cfg(test)]
    pub(crate) fn steward_wants_visit(&self, id: EntityId) -> bool {
        let office = crate::OfficeId::new(id, crate::OfficeRank::Prefect);
        self.steward_visit_wanted(office, id)
    }

    /// Whether a villager walking to `dest` stopped or died: its turn is a
    /// visit, which claims the arrival or frees the slot.
    pub(super) fn steward_transfer_settled(&self, dest: EntityId) -> bool {
        self.economy.stewards.transfers.to(dest).any(|worker| {
            self.unit(worker).is_none_or(|u| {
                u.hp == 0 || (!u.moving && !u.planning && !self.office_transfer_held(u.id))
            })
        })
    }

    /// A transfer to a visited `dest` that ended: its villager died, or stopped
    /// outside the domain.
    pub(super) fn steward_transfer_over(&self, worker: EntityId, dest: EntityId) -> bool {
        self.unit(worker).is_none_or(|u| {
            u.hp == 0
                || (!u.moving
                    && !u.planning
                    && !self.office_transfer_held(u.id)
                    && !self.economy.steward_homes[&dest].owns(u.position))
        })
    }

    /// A due domain is visited when its full visit is due, its zone or census
    /// needs work, or one of its villagers or boats waits for work now; its
    /// other turns cost this look alone (#978).
    pub(super) fn steward_visit_wanted(&self, office: crate::OfficeId, id: EntityId) -> bool {
        let now = self.tick.0;
        let Some(home) = self.economy.steward_homes.get(&id) else {
            return true;
        };
        // A restored domain waits for its zone: visited before it, the Steward
        // would claim by distance alone and stop what the zone then takes away.
        if self.economy.walking.staggering(now)
            && home.walking.is_none()
            && self
                .economy
                .walking
                .stewards
                .awaiting_first_look(home.player)
        {
            return false;
        }
        if now >= home.visit_by || home.walk_recheck || !home.census_done {
            return true;
        }
        // The owner changed the domain's settings: they apply on this turn.
        if let Some(crate::Goal::Economy(settings)) = self
            .office(office)
            .and_then(|office| office.intent(now))
            .map(|intent| intent.goal)
            && settings != home.settings
        {
            return true;
        }
        // The watchdog's interval ran out for a busy worker without progress.
        // Once a visit marked it stalled, later checks wait for full visits:
        // a worker still queued for an approach or a drop-off stays past its
        // interval without anything new for the watchdog to do.
        let timeout =
            super::super::watchdog::STEWARD_STALL_SECONDS * u64::from(self.config.tick_hz);
        let stalls = |unit: &EntityId| {
            home.stalls
                .get(unit)
                .is_some_and(|stall| !stall.stalled && now.saturating_sub(stall.since) >= timeout)
        };
        if home.workers.iter().chain(&home.navy.ships).any(stalls) {
            return true;
        }
        let waits = |unit: EntityId| {
            if home.unemployed.get(&unit).is_some_and(|u| u.retry_at > now) {
                return false;
            }
            match self.unit(unit) {
                Some(u) if u.kind == UnitKind::FishingShip => {
                    u.hp > 0
                        && u.task == crate::UnitTask::Idle
                        && !u.moving
                        && !u.planning
                        && !self.economy.gatherers.contains_key(&unit)
                        && self.steward_controller(unit).is_none_or(|c| c == id)
                }
                Some(_) => self.steward_worker_idle(unit, id),
                None => false,
            }
        };
        home.workers
            .iter()
            .chain(&home.navy.ships)
            .chain(&home.members)
            .any(|&unit| waits(unit))
    }

    pub(super) fn steward_idle(
        &mut self,
        id: EntityId,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) -> Vec<EntityId> {
        let mut unemployed = Vec::new();
        let now = self.tick.0;
        let period = self.config.ticks(STEWARD_RULES.period_ticks);
        let full_visit = self.config.ticks(STEWARD_RULES.full_visit_ticks);
        if let Some(home) = self.economy.steward_homes.get_mut(&id) {
            let units = &self.units;
            let lookup = &self.lookup;
            home.unemployed
                .retain(|worker, _| lookup.get(worker).is_some_and(|&i| units[i].state.hp > 0));
        }
        let offer = self.steward_offer(s);
        s.offer = Some(offer);
        let after = s.home.worker_after;
        let split = after.map_or(0, |id| s.units.partition_point(|u| u.id <= id));
        let ids: Vec<_> = s.units[split..]
            .iter()
            .chain(&s.units[..split])
            .map(|u| u.id)
            .collect();
        // Office mode: after one full search, the domain's known offers
        // (`bulk.rs`).
        let bulk = self.steward_domain_unwatched(s);
        let mut searched = false;
        for worker in ids {
            if !self.steward_worker_idle(worker, id) {
                continue;
            }
            // Retry even if the recorded offer is unchanged: a route or
            // work spot can clear without a change to the domain's offers.
            // A changed offer is tried at most once per full visit: in a
            // large economy it changes on nearly every turn (#978).
            if self.economy.steward_homes[&id]
                .unemployed
                .get(&worker)
                .is_some_and(|u| {
                    u.retry_at > now && (u.offer == offer || now < u.tried_at + full_visit)
                })
            {
                continue;
            }
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                home.worker_after = Some(worker);
            }
            s.avoid = self.economy.steward_homes[&id].stalls.get(&worker).copied();
            let span = self.steward_span("steward_job");
            let job = if bulk && searched {
                match self.steward_bulk_job(worker, s, budget, work) {
                    Some(None) => self.steward_job(worker, s, budget, work),
                    found => found.flatten(),
                }
            } else {
                searched = true;
                self.steward_job(worker, s, budget, work)
            };
            drop(span);
            s.avoid = None;
            if let Some(kind) = job {
                s.forget_jobs();
                self.economy.stewards.relocated.remove(&worker);
                if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                    home.unemployed.remove(&worker);
                }
                self.claim_steward_worker(id, worker, kind);
                changed.push(worker);
            } else {
                if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                    let entry = home.unemployed.entry(worker).or_default();
                    entry.tries = entry.tries.saturating_add(1);
                    entry.retry_at = now + (period << (entry.tries - 1).min(5));
                    entry.offer = offer;
                    entry.tried_at = now;
                }
                // The search ran and found no work for this villager here.
                unemployed.push(worker);
            }
        }
        unemployed
    }
}
