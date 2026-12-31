//! Shared automatic construction for placed foundations.
use super::super::gathering::WorkTarget;
use super::{super::buildings::BUILD_WORK_PER_BASE_TICK, *};
use crate::game_world::{IdMap, IdTree, parallel};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Bound::{Excluded, Unbounded},
};

mod reach;
mod roster;
#[cfg(test)]
mod tests;
mod upkeep;
mod works;

use roster::{Roster, Tier, Vacancy};

const WORKS_REACH: i32 = 128;
const RESIDENTS_PER_BUILDER: usize = 2;
const RESIDENTS_PER_BORROW: usize = 4;
// A player's own gatherers answer a foundation only from nearby.
const MANUAL_REACH: i32 = 64;

#[derive(Debug, Default)]
pub(crate) struct ConstructionDispatch {
    pub(crate) sites: IdMap<Option<EntityId>>,
    pub(crate) cursor: Option<EntityId>,
    repairs: works::Repairs,
    /// Manual gatherers lent to construction and the job each one returns to.
    pub(crate) lent: IdMap<(aoe_map::ResourceKind, WorkTarget)>,
    /// Villagers a Vassal's works hired and that no Steward owns. When their
    /// job ends they return to an office instead of idling where they stand.
    pub(crate) hired: IdTree,
    /// A Steward's villagers that went on to a foundation outside its domain,
    /// and that Steward: they stay on its roster and walk back to it when
    /// nothing is left to build near them.
    pub(crate) loaned: IdMap<EntityId>,
    pub(crate) hands: super::continuation::hands::IdleHands,
    /// Sites none of their candidates had a way to when last asked. A
    /// restore drops it, and the next sweep finds them again.
    parked: IdTree,
}

impl GameWorld {
    pub(in super::super) fn placement_builders(
        &self,
        player: PlayerId,
        builders: &[EntityId],
        trap: bool,
    ) -> Result<Vec<EntityId>, EconomyError> {
        if builders.is_empty() && !trap {
            return Ok(Vec::new());
        }
        self.validate_builders(player, builders, trap)
    }

    pub(in super::super) fn queue_foundations(
        &mut self,
        ids: &[EntityId],
        vassal: Option<EntityId>,
    ) {
        self.economy
            .dispatch
            .sites
            .extend(ids.iter().map(|&id| (id, vassal)));
        if let Some(holder) = vassal {
            for &id in ids {
                self.open_master_builder(holder, id);
            }
        }
    }

    pub(in super::super) fn dispatch_construction(&mut self, changed: &mut Vec<EntityId>) {
        let period = self.config.ticks(4);
        self.steward_repairs(changed);
        let dispatch = &self.economy.dispatch;
        if !dispatch.loaned.is_empty() && self.tick.0.is_multiple_of(period) {
            self.loaned_builders_return();
        }
        // Loans end with their builder job, also when no foundation is queued.
        if self.tick.0.is_multiple_of(period) && !self.economy.dispatch.lent.is_empty() {
            let working = &self.economy.builders;
            self.economy
                .dispatch
                .lent
                .retain(|id, _| working.contains_key(id));
        }
        let dispatch = &self.economy.dispatch;
        if dispatch.sites.is_empty() || !self.tick.0.is_multiple_of(period) {
            return;
        }
        // Spread a sweep of the queued sites across roughly one game second.
        // Dispatch throughput grows with the queue instead of capping the world.
        let passes_per_second = u64::from(self.config.tick_hz).div_ceil(period) as usize;
        let sites_this_pass = dispatch.sites.len().div_ceil(passes_per_second);
        let (cursor, sites) = dispatch.sites_for_pass(sites_this_pass);
        let census = self.unit_census();
        let mut builders = self.crew_load(&sites);
        if !self.economy.dispatch.hired.is_empty() {
            let working = &self.economy.builders;
            self.economy
                .dispatch
                .hired
                .retain(|id| working.contains_key(id));
        }
        let automatic = std::mem::replace(&mut self.economy.stewards.automatic, true);
        let mut rosters = self.hiring_rosters(&sites);
        self.economy.dispatch.cursor = cursor;
        for id in sites {
            let Some(player) = self.economy.buildings.get(&id).map(|b| b.player) else {
                self.retire_construction_site(id);
                continue;
            };
            let villagers = census
                .get(&player)
                .map_or(0, |row| row[UnitKind::Villager as usize] as usize);
            let castellan = self.economy.dispatch.sites.get(&id).copied().flatten();
            let (limit, borrow_limit) = if castellan.is_some() {
                let Some((_, settings)) = self.master_builder_order(id) else {
                    continue;
                };
                settings.crew_limits(villagers)
            } else {
                (
                    (villagers / RESIDENTS_PER_BUILDER).max(1),
                    (villagers / RESIDENTS_PER_BORROW).max(1),
                )
            };
            let (active, borrowed) = builders.entry(player).or_default();
            let (assigned, taken) = self.dispatch_foundation(
                id,
                limit.saturating_sub(*active),
                borrow_limit.saturating_sub(*borrowed),
                &mut rosters,
                changed,
            );
            *active += assigned;
            *borrowed += taken;
            if castellan.is_some() {
                self.master_builder_report(id);
            }
        }
        self.economy.stewards.automatic = automatic;
    }

    /// Only players hiring this pass need counts, but every crew of
    /// such a player counts, even at sites outside the pass.
    fn crew_load(&self, sites: &[EntityId]) -> BTreeMap<PlayerId, (usize, usize)> {
        let mut load = BTreeMap::new();
        let buildings = &self.economy.buildings;
        for site in sites {
            if let Some(b) = buildings.get(site) {
                load.entry(b.player).or_insert((0, 0));
            }
        }
        let dispatch = &self.economy.dispatch;
        for (&id, crew) in &self.economy.builders.members {
            let Some(b) = buildings
                .get(&id)
                .filter(|b| b.kind != BuildingKind::FishTrap)
            else {
                continue;
            };
            let Some((active, borrowed)) = load.get_mut(&b.player) else {
                continue;
            };
            // A Steward's seeder starts a food job. Far-view Farms
            // still use a shared construction slot.
            let farm = b.kind == BuildingKind::Farm && !dispatch.sites.contains_key(&id);
            for &worker in crew {
                // Only a recorded loan or a seeder needs the full check
                // of the worker's current position and its Steward's seat.
                let held = self
                    .economy
                    .stewards
                    .controlled
                    .get(&worker)
                    .and_then(|(s, _)| self.economy.steward_homes.get(s))
                    .is_some_and(|home| home.holds_job(worker));
                let managed = (farm || held) && self.steward_controller(worker).is_some();
                *active += usize::from(!(farm && managed));
                *borrowed += usize::from((held && managed) || dispatch.lent.contains_key(&worker));
            }
        }
        load
    }

    /// Builders that physically fit along the footprint's edges.
    pub(super) fn builder_slots(&self, b: &crate::GameBuilding) -> usize {
        2 * (b.footprint.width() + b.footprint.height()) as usize
    }

    pub(super) fn automatic_builder_limit(&self, b: &crate::GameBuilding) -> usize {
        let remaining = b.work_total.saturating_sub(b.work_done);
        let work_per_builder = 20 * u64::from(self.config.tick_hz) * BUILD_WORK_PER_BASE_TICK;
        let footprint = b.footprint;
        let edges = 2 * (footprint.width() + footprint.height()) as usize;
        (remaining.div_ceil(work_per_builder) as usize).clamp(1, edges)
    }

    fn dispatch_foundation(
        &mut self,
        id: EntityId,
        capacity: usize,
        borrow_capacity: usize,
        rosters: &mut BTreeMap<PlayerId, Roster>,
        changed: &mut Vec<EntityId>,
    ) -> (usize, usize) {
        let Some(b) = self
            .building(id)
            .filter(|b| b.hp > 0 && (!b.is_complete() || b.hp < b.max_hp))
        else {
            self.retire_construction_site(id);
            return (0, 0);
        };
        let (player, footprint) = (b.player, b.footprint);
        let works = self.economy.dispatch.is_works(id);
        let works_repair = b.is_complete() && works;
        // No crew is sent where an armed enemy is: the office hires again
        // when it has left (#2283).
        if self.office_danger_at(player, footprint.min) {
            return (0, 0);
        }
        let need = self.automatic_builder_limit(&b);
        let assigned = self.economy.builders.assigned_count(id);
        if assigned > 0 {
            self.economy.dispatch.parked.remove(&id);
        }
        if assigned >= need {
            return (0, 0);
        }
        // An occupied site needs to clear even while all builders are busy.
        // Otherwise builders continuing nearby skip it and never free a slot.
        if self.foundation_has_blocker(id) {
            let moved = changed.len();
            let blocked = self.clear_foundation(id, changed).is_some();
            self.moved_applicants(rosters, &changed[moved..]);
            // Hire on the last step out. By the next sweep the same march
            // can be crossing this still walkable plan again.
            if blocked {
                return (0, 0);
            }
        }
        // A full crew still takes villagers its Steward found no work for:
        // the crew limit keeps gatherers gathering, and these gather nothing.
        let jobless_only = capacity == 0;
        let (reach, target) = if works {
            (
                WORKS_REACH,
                TileRect::from_xywh(footprint.min.x, footprint.min.y, 1, 1),
            )
        } else {
            (AUTOMATIC_REACH, footprint)
        };
        // Hundreds of sites may be posted at once: they share their realm's
        // roster, which follows every villager a foundation displaces.
        let roster = rosters
            .entry(player)
            .or_insert_with(|| self.hiring_roster(player));
        self.route_metrics.crew_searches += 1;
        let vacancy = Vacancy {
            footprint,
            target,
            reach,
            works,
            jobless_only,
        };
        let candidates = self.candidates_for(roster, &vacancy);
        #[cfg(test)]
        self.assert_candidates(roster, &vacancy, &candidates);
        // Nobody free is near a site its owner placed outside any Steward's
        // domain: the Vassal of the land takes it over and sends a crew from
        // farther away.
        if candidates.is_empty()
            && !works
            && !jobless_only
            && assigned == 0
            && aoe_core::WorldPosition::from_tile_center(footprint.min)
                .is_ok_and(|at| !self.steward_claims(player, id, at))
            && let Some(holder) = self.vassal_over(player, footprint)
        {
            self.route_metrics.sites_to_vassal += 1;
            self.queue_foundations(&[id], Some(holder));
            return (0, 0);
        }
        let wanted = if jobless_only {
            need - assigned
        } else {
            (need - assigned).min(capacity)
        };
        let tries = wanted + 2;
        // Only a crew that could be anyone's proves the site has no way.
        let may_park = !jobless_only && assigned == 0;
        let candidates = self.builders_with_a_way(id, candidates, tries, may_park);
        let mut admitted = 0;
        let mut borrowed = 0;
        for (tier, _, worker) in candidates {
            let from_gathering = tier > Tier::Idle;
            if from_gathering && borrowed >= borrow_capacity {
                break;
            }
            let job = (tier == Tier::Manual)
                .then(|| self.economy.gatherers.get(&worker))
                .flatten()
                .map(|task| {
                    let target = task
                        .animal
                        .map(WorkTarget::Animal)
                        .or_else(|| task.farm.map(WorkTarget::Farm))
                        .unwrap_or(WorkTarget::Node(task.node));
                    (task.kind, target)
                });
            if self.issue_construct(player, &[worker], id).is_ok() {
                if works_repair && let Some(task) = self.economy.builders.get_mut(&worker) {
                    task.works_repair = true;
                }
                if let Some(job) = job {
                    self.economy.dispatch.lent.insert(worker, job);
                }
                if works && self.steward_controller(worker).is_none() {
                    self.economy.dispatch.hired.insert(worker);
                }
                changed.push(worker);
                borrowed += usize::from(from_gathering);
                admitted += 1;
                if admitted == wanted {
                    break;
                }
            }
        }
        (admitted, borrowed)
    }
}

impl ConstructionDispatch {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.sites.storage_bytes()
            + self.lent.storage_bytes()
            + self.hired.storage_bytes()
            + self.loaned.storage_bytes()
            + self.parked.storage_bytes()
    }
}
