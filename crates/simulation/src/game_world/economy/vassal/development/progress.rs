//! Which foundations of a domain advance, and which no builder can reach.
use super::*;

#[derive(Debug)]
pub(in crate::game_world::economy::vassal) enum FoundationProgress {
    Watching { done: u64, since: u64 },
    Disconnected,
}

impl GameWorld {
    /// No builder can get to the site, so it takes no place in the works.
    pub(super) fn without_way(&self, d: &Domain, site: EntityId) -> bool {
        self.construction_parked(site)
            || matches!(
                d.progress.get(&site),
                Some(FoundationProgress::Disconnected)
            )
    }

    /// A builder found a way to a site given up as cut off.
    pub(in crate::game_world) fn vassal_site_has_way(&mut self, vassal: EntityId, site: EntityId) {
        let Some(tile) = self.economy.buildings.get(&site).map(|b| b.footprint.min) else {
            return;
        };
        if let Some(d) = self.economy.vassals.domains.get_mut(&vassal)
            && matches!(
                d.progress.get(&site),
                Some(FoundationProgress::Disconnected)
            )
        {
            d.progress.remove(&site);
            d.refused.remove(&tile);
        }
    }

    pub(super) fn observe_vassal_progress(&mut self, id: EntityId, work: &work::Workload) {
        let tick = self.tick.0;
        let timeout = u64::from(self.config.tick_hz) * 60;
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
            if matches!(
                domain.progress.get(&site),
                Some(FoundationProgress::Disconnected)
            ) {
                continue;
            }
            if self.economy.builders.assigned_count(site) > 0 {
                domain.watch_foundation(&buildings[&site], tick, timeout);
            } else if !domain.refused.contains_key(&job.tile)
                && probe.is_none_or(|next| probe_key(site) < probe_key(next))
            {
                probe = Some(site);
            }
        }
        // Bound the proof to one unstaffed site per visit. Building IDs give a
        // stable order across replans. New IDs wait for the next sweep, so
        // continuous construction cannot postpone the wrap to older sites.
        let Some(site) = probe else {
            return;
        };
        let b = &self.economy.buildings[&site];
        let unreachable = self.validate_foundation_reach(b.player, &[], b.footprint)
            == Err(EconomyError::Movement(crate::GameWorldError::Unreachable));
        let occupied = !unreachable && self.foreign_foundation_blocker(site);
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
            domain
                .progress
                .insert(site, FoundationProgress::Disconnected);
            domain.refuse_foundation(b.footprint.min, tick);
        } else if occupied || domain.progress.contains_key(&site) {
            domain.watch_foundation(b, tick, timeout);
        }
    }
}

impl Domain {
    fn watch_foundation(&mut self, building: &crate::GameBuilding, tick: u64, timeout: u64) {
        let progress = self
            .progress
            .entry(building.id)
            .or_insert(FoundationProgress::Watching {
                done: building.work_done,
                since: tick,
            });
        let FoundationProgress::Watching { done, since } = progress else {
            return;
        };
        if *done != building.work_done {
            *done = building.work_done;
            *since = tick;
        }
        if tick.saturating_sub(*since) >= timeout {
            self.refuse_foundation(building.footprint.min, tick);
        }
    }

    fn refuse_foundation(&mut self, tile: TileCoord, tick: u64) {
        if let std::collections::btree_map::Entry::Vacant(entry) = self.refused.entry(tile) {
            entry.insert(tick + 600);
            self.request_replan(tick + plan::REFUSED_REPLAN_TICKS);
        }
    }
}
