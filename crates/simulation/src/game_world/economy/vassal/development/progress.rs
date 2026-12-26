//! Foundations of a domain that cannot go on where they are: no builder can
//! reach them, or a foreign unit stands on a tower's or a gate's. Any other
//! waits for its builders, however long they take.
use super::*;

/// The proof that no builder can get to a foundation.
#[derive(Debug)]
pub(in crate::game_world::economy::vassal) struct FoundationProgress;

impl GameWorld {
    /// No builder can get to the site, so it takes no place in the works.
    pub(super) fn without_way(&self, d: &Domain, site: EntityId) -> bool {
        self.construction_parked(site) || d.progress.contains_key(&site)
    }

    /// A builder found a way to a site given up as cut off.
    pub(in crate::game_world) fn vassal_site_has_way(&mut self, vassal: EntityId, site: EntityId) {
        let Some(tile) = self.economy.buildings.get(&site).map(|b| b.footprint.min) else {
            return;
        };
        if let Some(d) = self.economy.vassals.domains.get_mut(&vassal)
            && d.progress.remove(&site).is_some()
        {
            d.refused.remove(&tile);
        }
    }

    pub(super) fn observe_vassal_progress(&mut self, id: EntityId, work: &work::Workload) {
        let buildings = &self.economy.buildings;
        let Some(domain) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        domain.progress.retain(|site, _| {
            buildings
                .get(site)
                .is_some_and(|b| b.hp > 0 && !b.is_complete())
        });
        let scan = domain.reach_scan;
        let in_sweep =
            |site: EntityId| scan.is_some_and(|(last, end)| last < site && u64::from(site.0) < end);
        let probe_key = |site| (!in_sweep(site), site);
        let mut probe = None;
        for &(site, job) in &work.open {
            if !domain.progress.contains_key(&site)
                && self.economy.builders.assigned_count(site) == 0
                && !domain.refused.contains_key(&job.tile)
                && probe.is_none_or(|next| probe_key(site) < probe_key(next))
            {
                probe = Some(site);
            }
        }
        // Bound the look to one unstaffed site per visit. Building IDs give a
        // stable order across replans. New IDs wait for the next sweep, so
        // continuous construction cannot postpone the wrap to older sites.
        let Some(site) = probe else {
            return;
        };
        let b = &self.economy.buildings[&site];
        let unreachable = self.validate_foundation_reach(b.player, &[], b.footprint)
            == Err(EconomyError::Movement(crate::GameWorldError::Unreachable));
        // A tower can go elsewhere, and walls stop waiting for a refused gate.
        // A wall or a road has no other place: it waits for the unit to leave.
        let occupied = !unreachable
            && (b.kind.is_tower() || b.kind.is_gate())
            && self.foreign_unit_stays_on(site);
        self.route_metrics.sites_occupied += u64::from(occupied);
        let Some(domain) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        let end = scan
            .filter(|_| in_sweep(site))
            .map_or(self.next_entity_id, |(_, end)| end);
        domain.reach_scan = Some((site, end));
        if unreachable {
            // Remember the proof for this paid foundation even when the
            // tile's temporary placement refusal expires.
            domain.progress.insert(site, FoundationProgress);
        }
        if unreachable || occupied {
            domain.refuse(b.footprint.min, self.tick.0);
        }
    }
}
