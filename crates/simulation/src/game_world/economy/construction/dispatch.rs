//! Shared automatic construction for placed foundations.
use super::super::gathering::WorkTarget;
use super::{super::buildings::BUILD_WORK_PER_BASE_TICK, *};
use std::{
    collections::BTreeMap,
    ops::Bound::{Excluded, Unbounded},
};

#[cfg(test)]
mod tests;
mod works;

const WORKS_REACH: i32 = 128;
const RESIDENTS_PER_BUILDER: usize = 2;
const RESIDENTS_PER_BORROW: usize = 4;
// A player's own gatherers answer a foundation only from nearby.
const MANUAL_REACH: i32 = 64;

#[derive(Debug, Default)]
pub(crate) struct ConstructionDispatch {
    pub(crate) sites: BTreeMap<EntityId, Option<EntityId>>,
    pub(crate) cursor: Option<EntityId>,
    repairs: works::Repairs,
    /// Manual gatherers lent to construction and the job each one returns to.
    /// Like Steward held jobs this is transient: a restore drops it.
    pub(crate) lent: BTreeMap<EntityId, (aoe_map::ResourceKind, WorkTarget)>,
    /// Villagers a Vassal's works hired and that no Steward owns. When their
    /// job ends they return to an office instead of idling where they stand.
    /// Transient like `lent`: a restore drops it.
    pub(crate) hired: std::collections::BTreeSet<EntityId>,
    pub(crate) hands: super::continuation::hands::IdleHands,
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
        let dispatch = &self.economy.dispatch;
        let period = self.config.ticks(4);
        if dispatch.sites.is_empty() || !self.tick.0.is_multiple_of(period) {
            return;
        }
        // Spread a sweep of the queued sites across roughly one game second.
        // Dispatch throughput grows with the queue instead of capping the world.
        let passes_per_second = u64::from(self.config.tick_hz).div_ceil(period) as usize;
        let sites_this_pass = dispatch.sites.len().div_ceil(passes_per_second);
        let (cursor, sites) = dispatch.sites_for_pass(sites_this_pass);
        let census = self.unit_census();
        let mut builders = BTreeMap::<PlayerId, (usize, usize)>::new();
        for (&worker, task) in &self.economy.builders {
            if let Some(building) = self.economy.buildings.get(&task.building)
                && building.kind != BuildingKind::FishTrap
            {
                let (active, borrowed) = builders.entry(building.player).or_default();
                *borrowed += usize::from(
                    self.steward_has_held_job(worker) || dispatch.lent.contains_key(&worker),
                );
                // A Steward's seeder is starting a food job. Far-view Farms
                // still use a shared construction slot.
                let steward_seeding = building.kind == BuildingKind::Farm
                    && !dispatch.sites.contains_key(&task.building)
                    && self.steward_controller(worker).is_some();
                *active += usize::from(!steward_seeding);
            }
        }
        if !self.economy.dispatch.lent.is_empty() {
            let working = &self.economy.builders;
            self.economy
                .dispatch
                .lent
                .retain(|id, _| working.contains_key(id));
        }
        if !self.economy.dispatch.hired.is_empty() {
            let working = &self.economy.builders;
            self.economy
                .dispatch
                .hired
                .retain(|id| working.contains_key(id));
        }
        let automatic = std::mem::replace(&mut self.economy.stewards.automatic, true);
        let mut rosters = BTreeMap::new();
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
        rosters: &mut BTreeMap<PlayerId, Vec<(EntityId, TileCoord)>>,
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
        let works = self
            .economy
            .dispatch
            .sites
            .get(&id)
            .is_some_and(Option::is_some);
        let works_repair = b.is_complete() && works;
        // No crew is sent where an armed enemy is: the office hires again
        // when it has left (#2283).
        if self.office_danger_at(player, footprint.min) {
            return (0, 0);
        }
        let need = self.automatic_builder_limit(&b);
        let assigned = self.economy.builders.assigned_count(id);
        if assigned >= need {
            return (0, 0);
        }
        // An occupied site needs to clear even while all builders are busy.
        // Otherwise builders continuing nearby skip it and never free a slot.
        if self.foundation_has_blocker(id) {
            self.clear_foundation(id, changed);
            rosters.remove(&player);
            return (0, 0);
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
        let area = TileRect::from_xywh(
            target.min.x - reach,
            target.min.y - reach,
            target.width() + 2 * reach,
            target.height() + 2 * reach,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut candidates = Vec::new();
        // Hundreds of sites may be posted at once. Snapshot the owner's residents
        // once per pass, not every soldier from every site.
        // Clearing a footprint can displace residents and drops that list.
        let roster = rosters.entry(player).or_insert_with(|| {
            self.economy
                .villagers
                .get(&player)
                .into_iter()
                .flatten()
                .filter_map(|&id| {
                    let unit = &self.units[*self.lookup.get(&id)?].state;
                    (unit.hp > 0
                        && unit.player == player
                        && unit.kind == UnitKind::Villager
                        && !self.embarked(id)
                        && !self.economy.builders.contains_key(&id))
                    .then(|| (id, unit.position.tile_floor()))
                })
                .collect()
        });
        self.route_metrics.crew_searches += 1;
        for &(worker, at) in roster.iter() {
            if !area.contains(at) || self.office_danger_at(player, at) {
                continue;
            }
            let distance = foundations::footprint_gap(at, target);
            if distance > (reach as u64).pow(2) {
                continue;
            }
            // Recheck the live assignment, since an earlier site can hire this worker.
            let Some(&index) = self.lookup.get(&worker) else {
                continue;
            };
            let u = &self.units[index].state;
            if self.economy.builders.contains_key(&u.id) {
                continue;
            }
            if u.carried.is_some()
                || u.attack_target.is_some()
                || self.economy.stewards.transfers.contains_key(&u.id)
                || self.economy.garrison_orders.contains_key(&u.id)
                || self.steward_has_held_job(u.id)
            {
                continue;
            }
            let gathering = self.economy.gatherers.contains_key(&u.id);
            let manual = self.economy.stewards.manual.contains(&u.id);
            let idle =
                !manual && u.task == UnitTask::Idle && !u.moving && !u.planning && !gathering;
            let steward = self.steward_controller(u.id);
            if let Some(steward) = steward
                && !self.economy.steward_homes[&steward].covers(footprint, 1)
            {
                continue;
            }
            // Idle first, then Steward-managed gatherers, then the player's own.
            let tier = if idle {
                0
            } else if gathering && steward.is_some() {
                1
            } else if gathering && distance <= (MANUAL_REACH as u64).pow(2) {
                2
            } else {
                continue;
            };
            // A Vassal's works never take a villager a Steward owns or is
            // walking in, nor one standing in its owner's Steward domain that
            // the Steward has not adopted yet. The one loan is a villager the
            // Steward found no work for: it stays the Steward's meanwhile and
            // returns to its job pass, never to idle elsewhere.
            if works
                && self.steward_claims(player, u.id, u.position)
                && !(tier == 0 && steward.is_some() && self.steward_found_no_work(u.id))
            {
                continue;
            }
            if jobless_only && (tier != 0 || !self.steward_found_no_work(u.id)) {
                continue;
            }
            candidates.push((tier, distance, u.id));
        }
        let wanted = if jobless_only {
            need - assigned
        } else {
            (need - assigned).min(capacity)
        };
        let tries = wanted + 2;
        if candidates.len() > tries {
            candidates.select_nth_unstable(tries);
            candidates.truncate(tries);
        }
        candidates.sort_unstable();
        let mut admitted = 0;
        let mut borrowed = 0;
        for (tier, _, worker) in candidates {
            let from_gathering = tier > 0;
            if from_gathering && borrowed >= borrow_capacity {
                break;
            }
            let job = (tier == 2)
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
