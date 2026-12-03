use super::*;
use crate::STEWARD_RULES;

impl GameWorld {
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
        for worker in ids {
            if !self.steward_worker_idle(worker, id) {
                continue;
            }
            // Retry even if the recorded offer is unchanged: a route or
            // work spot can clear without a change to the domain's offers.
            if self.economy.steward_homes[&id]
                .unemployed
                .get(&worker)
                .is_some_and(|u| u.retry_at > now && u.offer == offer)
            {
                continue;
            }
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                home.worker_after = Some(worker);
            }
            s.avoid = self.economy.steward_homes[&id].stalls.get(&worker).copied();
            let span = self.steward_span("steward_job");
            let job = self.steward_job(worker, s, budget, work);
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
                }
                // The search ran and found no work for this villager here.
                unemployed.push(worker);
            }
        }
        unemployed
    }
}
