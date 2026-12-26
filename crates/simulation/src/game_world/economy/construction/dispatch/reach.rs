//! A site is only offered villagers who can walk to it: the nearest few may
//! be walled off while one further away is not (#1063). The region labels
//! answer that without a route search.
use super::*;

impl GameWorld {
    /// No villager offered to `site` could walk there.
    pub(in crate::game_world) fn construction_parked(&self, site: EntityId) -> bool {
        self.economy.dispatch.parked.contains(&site)
    }

    /// The first `tries` of `candidates`, best first, who have a way to `id`.
    /// With `may_park`, a site none of them can reach is marked as such until
    /// a later sweep finds somebody who can.
    pub(super) fn builders_with_a_way(
        &mut self,
        id: EntityId,
        mut candidates: Vec<(Tier, u64, EntityId)>,
        tries: usize,
        may_park: bool,
    ) -> Vec<(Tier, u64, EntityId)> {
        // With nobody to send there is no door to test and no evidence
        // for parking the site or bringing it back into service.
        if candidates.is_empty() {
            return candidates;
        }
        candidates.sort_unstable();
        let bucket = aoe_map::LandBucket::for_radius(UnitKind::Villager.collision_radius());
        let site = self
            .economy
            .buildings
            .get(&id)
            .map(|b| (b.player, b.kind, b.footprint));
        let (Some(bucket), Some((player, kind, footprint))) = (bucket, site) else {
            return candidates;
        };
        // Fish traps are built from the water.
        if kind == BuildingKind::FishTrap {
            candidates.truncate(tries);
            return candidates;
        }
        let mut goals = perimeter(footprint);
        goals.retain(|&tile| self.cached_tile_passable(tile));
        // Villagers on one piece of ground share the answer.
        let mut known = BTreeMap::new();
        let mut found = Vec::new();
        for candidate in candidates {
            if found.len() == tries {
                break;
            }
            let Some(unit) = self.unit(candidate.2) else {
                continue;
            };
            let from = self.route_origin(unit.kind, unit.position).tile_floor();
            // An unreadable map is left to the order itself to report.
            let ask = || {
                self.land_reachable_any(player, bucket, from, &goals)
                    .unwrap_or(true)
            };
            let reaches = match self.land_ground(bucket, from) {
                Some(ground) => *known.entry(ground).or_insert_with(ask),
                None => ask(),
            };
            if reaches {
                found.push(candidate);
            }
        }
        if !found.is_empty() {
            self.economy.dispatch.parked.remove(&id);
            if let Some(holder) = self.economy.dispatch.sites.get(&id).copied().flatten() {
                self.vassal_site_has_way(holder, id);
            }
        } else if may_park && self.economy.dispatch.parked.insert(id) {
            self.route_metrics.sites_cut_off += 1;
        }
        found
    }
}
