//! An unseen AI castle with building turned off keeps the foundations
//! that were actually bought. Survey the next network on resumption,
//! when the treasury, builders and crossings can be different.
use super::*;

impl GameWorld {
    pub(in super::super) fn works_paused(&self, d: &Domain) -> bool {
        d.status.settings.speed == 0
            && self.realm_knows_map(d.player)
            && !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&d.player)
            && !self.watched_tile(d.center)
    }

    pub(super) fn defer_unpaid_work(&mut self, id: EntityId) {
        let d = &self.economy.vassals.domains[&id];
        let first = d.status.wait != VassalWait::Paused
            || !d.plan.is_empty()
            || d.pending.is_some()
            || d.network_dirty;
        let paid = first.then(|| {
            let mut ids = self.paid_vassal_work(id, d.player, d.center);
            // Recover production as well as defensive sites. Retain the
            // domain's assigned sites even when another plan replaces it.
            for site in &d.plan {
                if let Some(b) = self.building_at_for(d.player, site.tile)
                    && self.economy.buildings.get(&b).is_some_and(|b| {
                        b.player == d.player && b.hp > 0 && !b.is_complete() && b.kind == site.kind
                    })
                {
                    ids.push(b);
                }
            }
            ids.extend(d.paid.iter().copied());
            ids.extend(
                self.economy
                    .dispatch
                    .sites
                    .iter()
                    .filter_map(|(&site, &owner)| (owner == Some(id)).then_some(site)),
            );
            ids.sort_unstable();
            ids.dedup();
            ids.retain(|b| {
                self.economy
                    .buildings
                    .get(b)
                    .is_some_and(|b| b.player == d.player && !b.is_complete() && b.hp > 0)
            });
            ids
        });
        if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
            if let Some(paid) = paid {
                self.route_metrics.paused_sites += paid.len() as u64;
                d.paid = paid;
            }
            d.plan.clear();
            d.pending = None;
            d.replan_at = None;
            d.network_dirty = false;
            self.economy.vassals.planning.remove(&id);
            self.route_metrics.paused_plans += 1;
        }
    }
}
