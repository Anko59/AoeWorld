//! Crews for road foundations far from every office's own reach.
//!
//! The dispatcher hires for a Steward's site only beside it, and for a
//! Vassal's works within his land. A road between two towns goes farther, so
//! named villagers are sent to foundations nobody works on, as a Governor
//! sends one to found a town.
use super::super::placement::distance_squared;
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[cfg(test)]
#[path = "../../tests/economy/main_roads/crew.rs"]
mod tests;

/// One villager in this many may lay roads; a smaller realm has none to spare.
const VILLAGERS_PER_HAND: usize = 20;
/// Foundations one villager is given at once; finished with them, it goes on
/// to the next ones near it.
const SITES_PER_HAND: usize = 8;
/// Reference ticks before a crew is looked for again when nobody was free.
const RETRY: u64 = 200;

/// An idle villager is worth twice the walk of a gatherer. Price each
/// walk once and take candidates in order only until one can reach.
fn by_walk(
    free: &[(bool, TileCoord, EntityId)],
    first: TileCoord,
) -> impl Iterator<Item = (usize, EntityId)> + use<> {
    let mut ranked: BinaryHeap<_> = free
        .iter()
        .enumerate()
        .map(|(index, &(gathering, at, id))| {
            let walk = distance_squared(at, first);
            Reverse((if gathering { walk } else { walk / 4 }, id, index))
        })
        .collect();
    std::iter::from_fn(move || ranked.pop().map(|Reverse((_, id, index))| (index, id)))
}

impl GameWorld {
    /// A Steward sits in one of the player's towns and manages villagers.
    pub(super) fn steward_at_work(&self, player: PlayerId) -> bool {
        self.economy
            .stewards
            .by_player
            .get(&player)
            .is_some_and(|seats| {
                seats.keys().any(|id| {
                    self.economy
                        .steward_homes
                        .get(id)
                        .is_some_and(|home| home.cap() > 0)
                })
            })
    }

    /// How many villagers the player spares for roads.
    pub(super) fn road_hands(&self, player: PlayerId) -> usize {
        let villagers = self.economy.villagers.get(&player);
        villagers.map_or(0, |ids| ids.len()) / VILLAGERS_PER_HAND
    }

    /// A villager an office may name for a job: whether it is gathering, and
    /// where it stands. Those under an order of their owner, at a building
    /// site, on a transfer or carrying a load are left alone.
    pub(in crate::game_world) fn available_hand(&self, id: EntityId) -> Option<(bool, TileCoord)> {
        let (gathering, at, _) = self.hand_status(id)?;
        Some((gathering, at))
    }

    fn hand_status(&self, id: EntityId) -> Option<(bool, TileCoord, Option<EntityId>)> {
        let u = self.unit(id)?;
        let gathering =
            self.economy.gatherers.contains_key(&id) || u.task == crate::UnitTask::Farming;
        if u.hp == 0
            || u.carried.is_some()
            || u.attack_target.is_some()
            || (!gathering && (u.task != crate::UnitTask::Idle || u.moving || u.planning))
            || self.embarked(id)
            || self.excluded_from_hiring(id)
            || self.economy.builders.contains_key(&id)
            || self.economy.stewards.transfers.contains_key(&id)
            || self.economy.garrison_orders.contains_key(&id)
        {
            return None;
        }
        // The same domain and seat check identifies the held job and
        // tells the road crew whether this is an owner's own gatherer.
        let steward = self.steward_controller(id);
        if steward.is_some_and(|s| self.economy.steward_homes[&s].holds_job(id)) {
            return None;
        }
        Some((gathering, u.position.tile_floor(), steward))
    }

    /// Sends villagers to the foundations once nobody works on any of them.
    pub(super) fn staff_main_road(
        &mut self,
        player: PlayerId,
        realm: &mut Realm,
        changed: &mut Vec<EntityId>,
    ) {
        let builders = &self.economy.builders;
        if self.tick.0 < realm.crew_at
            || realm
                .sites
                .iter()
                .any(|&id| builders.assigned_count(id) > 0)
        {
            return;
        }
        let sites: Vec<(EntityId, TileRect)> = realm
            .sites
            .iter()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| !self.office_danger_at(player, b.footprint.min))
            .map(|b| (b.id, b.footprint))
            .collect();
        let crew = self
            .road_hands(player)
            .min(sites.len().div_ceil(SITES_PER_HAND));
        if crew == 0 || !self.main_roads_wanted(player, sites[0].1.min) {
            return;
        }
        let mut free: Vec<(bool, TileCoord, EntityId)> = self
            .economy
            .villagers
            .get(&player)
            .into_iter()
            .flatten()
            .filter_map(|&id| {
                let (gathering, at, steward) = self.hand_status(id)?;
                // A gatherer of the owner's own stays at its job.
                ((!gathering || steward.is_some()) && !self.office_danger_at(player, at))
                    .then_some((gathering, at, id))
            })
            .collect();
        let mut sent = false;
        for part in sites.chunks(sites.len().div_ceil(crew)) {
            let (_, first) = part[0];
            let Some((place, worker)) = by_walk(&free, first.min)
                .find(|&(_, id)| self.validate_builders_reach(player, &[id], first).is_ok())
            else {
                break;
            };
            free.swap_remove(place);
            let targets: Vec<EntityId> = part.iter().map(|&(id, _)| id).collect();
            self.record_order_decisions(1);
            if self.assign_build_orders(&[worker], &targets, false) {
                // Like a villager hired for works, it returns to an office.
                if self.steward_controller(worker).is_none() {
                    self.economy.dispatch.hired.insert(worker);
                }
                changed.push(worker);
                sent = true;
            }
        }
        if !sent {
            realm.crew_at = self.tick.0 + self.config.ticks(RETRY);
        }
    }
}
