//! Empty accommodation is not a job. A distant AI town may ask another
//! for surplus labour only when it has visible spare work of its own.
//! The existing transfer registry counts workers already on the way.
use super::*;
use crate::game_world::IdMap;
use crate::game_world::economy::gathering::WorkTarget;
use crate::{Terrain, TileVisibility};
use aoe_map::ObjectKind;

impl GameWorld {
    /// Cap drops and orders in view keep their ordinary relocation policy.
    /// These offers last only for this batch of unemployed neighbours, so a
    /// town's places are counted up to `enough` for them.
    pub(in crate::game_world) fn steward_vacancies(
        &self,
        source: EntityId,
        worker: EntityId,
        enough: impl Fn(EntityId) -> usize,
    ) -> Option<IdMap<usize>> {
        let local = self.economy.steward_homes.get(&source)?;
        let player = local.player;
        // Only a realm office has an unlimited labour pool. A regular
        // appointment must still honour explicit limits on residents.
        if !self.realm_knows_map(player)
            || self.vision.human_seats.is_empty()
            || self.vision.human_seats.contains(&player)
            || self.economy.no_trips
            || self.watched_tile(local.center.tile_floor())
        {
            return None;
        }
        let mut openings = IdMap::new();
        let Some(towns) = self.economy.stewards.by_player.get(&player) else {
            return Some(openings);
        };
        for &id in towns.keys() {
            if id == source {
                continue;
            }
            let Some(home) = self.economy.steward_homes.get(&id) else {
                continue;
            };
            // Its own villagers' roads were tried when they last found nothing.
            let looks_in_vain = home.unemployed.iter().any(|(worker, u)| {
                !u.closed_in
                    && home.members.contains(worker)
                    && self.unit(*worker).is_some_and(|u| self.is_stray_idle(&u))
            });
            if !home.census_done || looks_in_vain || !self.active_steward(id) {
                continue;
            }
            let enough = enough(id);
            let mut vacant = 0;
            let mut accepts = [false; 4];
            for site in &home.building_scan.known {
                let Some(b) = self.economy.buildings.get(site) else {
                    continue;
                };
                if b.player != player || b.hp == 0 || !b.is_complete() {
                    continue;
                }
                for (active, kind) in accepts.iter_mut().zip(b.kind.rules().accepts) {
                    *active |= kind;
                }
                if b.kind == BuildingKind::Farm
                    && b.food_remaining.is_some_and(|n| n > 0)
                    && self.economy.gatherers.count_target(WorkTarget::Farm(*site)) == 0
                    && self.economy.builders.assigned_count(*site) == 0
                    && !self.farm_kept(*site, worker)
                    && !home
                        .held_jobs
                        .values()
                        .any(|held| held.target == WorkTarget::Farm(*site))
                    && home.covers(b.footprint, 0)
                {
                    vacant += 1;
                }
            }
            if !accepts[aoe_map::ResourceKind::Food as usize] {
                vacant = 0;
            }
            if let Terrain::Map { overlay, .. } = &self.terrain {
                for (kind, queue) in home.resources.candidates.iter().enumerate() {
                    if !accepts[kind] {
                        continue;
                    }
                    // One recruit per known source avoids sending a whole
                    // neighbourhood to the same tree. Check again on arrival.
                    vacant += queue
                        .iter()
                        .filter(|n| {
                            !matches!(n.object, ObjectKind::DeepFish | ObjectKind::ShoreFish)
                                && overlay.resource_available(**n)
                                && (self.realm_knows_map(player)
                                    || self.visibility(player, n.tile)
                                        != TileVisibility::Unexplored)
                                && WorldPosition::from_tile_center(n.tile)
                                    .is_ok_and(|at| home.owns(at))
                                && self.known_work_slot(n.id, n.kind, worker)
                        })
                        .take(enough.saturating_sub(vacant))
                        .count();
                }
            }
            if vacant > 0 {
                openings.insert(id, vacant);
            }
        }
        Some(openings)
    }
}
