//! Bounded build queues and deterministic foundation continuation.
use super::*;
use crate::game_world::IdMap;
use std::collections::BTreeMap;

mod crews;
pub(crate) mod hands;
mod nearby;

/// Foundations one villager may hold queued: a player at 70k-unit scale lays
/// dozens at once. Still bounded, so a client cannot grow a queue without limit.
const MAX_BUILD_QUEUE: usize = 2_048;

fn queue_space(used: usize) -> usize {
    MAX_BUILD_QUEUE.saturating_sub(used)
}

#[cfg(test)]
thread_local! {
    pub(super) static COMPLETION_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl GameWorld {
    /// Completed farms keep their builder across transient route/spot refusals.
    /// Spread retries over game seconds so a completion wave has bounded work.
    pub(super) fn retry_completed_farm(&mut self, worker: EntityId, farm: EntityId) -> bool {
        let Some(player) = self
            .building(farm)
            .filter(|b| b.kind == BuildingKind::Farm)
            .filter(|_| {
                self.unit(worker)
                    .is_none_or(|u| u.kind != UnitKind::Engineer)
            })
            .map(|b| b.player)
        else {
            return false;
        };
        if self
            .economy
            .builders
            .get(&worker)
            .is_some_and(|job| !job.queue.is_empty())
        {
            if !self.next_queued_build(worker) {
                self.finish_farm_builder(worker, player, farm);
            }
            return true;
        }
        let period = u64::from(self.config.tick_hz);
        if self.tick.0 % period == u64::from(worker.0) % period {
            self.finish_farm_builder(worker, player, farm);
        }
        true
    }

    pub(super) fn finish_farm_builder(
        &mut self,
        worker: EntityId,
        player: PlayerId,
        farm: EntityId,
    ) {
        self.release_builder(worker);
        let ordered = self.issue_farm(player, worker, farm);
        if ordered.is_ok() {
            // Its walk there may still fail: the farm stays its own meanwhile.
            self.remember_trade(worker, farm, BuildingKind::Farm);
        }
        let scared = matches!(ordered, Err(EconomyError::FarmUnavailable))
            && self.only_danger_keeps_from(player, worker, farm);
        if scared || matches!(ordered, Err(EconomyError::Movement(_))) {
            self.stop_stray_clock(worker);
            self.economy.builders.insert(
                worker,
                BuildTask {
                    building: farm,
                    works_repair: false,
                    attempts: 0,
                    queue: Vec::new(),
                },
            );
        }
    }

    /// A full field nobody else works, refused because an enemy is near: it is tried again.
    fn only_danger_keeps_from(&self, player: PlayerId, worker: EntityId, farm: EntityId) -> bool {
        let Some(field) = self.building(farm) else {
            return false;
        };
        let center = TileCoord::new(
            field.footprint.min.x + field.footprint.width() / 2,
            field.footprint.min.y + field.footprint.height() / 2,
        );
        let work = super::super::gathering::WorkTarget::Farm(farm);
        field.food_remaining.is_some_and(|food| food > 0)
            && self.economy.gatherers.occupied(work, worker) == 0
            && self.office_wary(player, center)
    }

    /// Sends a lent gatherer back to what it was gathering.
    pub(super) fn return_to_job(
        &mut self,
        player: PlayerId,
        builder: EntityId,
        target: super::super::gathering::WorkTarget,
    ) -> bool {
        use super::super::gathering::WorkTarget;
        match target {
            WorkTarget::Farm(farm) => self.issue_farm(player, builder, farm).is_ok(),
            WorkTarget::Node(node) => self.issue_gather(player, builder, node).is_ok(),
            WorkTarget::Animal(animal) => self.begin_carcass_gather(builder, animal).is_ok(),
        }
    }

    /// Complete every site before choosing follow-up jobs. Read the members
    /// of completed sites in builder order for deterministic reassignment.
    pub(super) fn finish_builders(
        &mut self,
        completed: &IdMap<(PlayerId, BuildingKind, TileRect)>,
        touched: &mut Vec<EntityId>,
    ) {
        let mut finished = completed
            .keys()
            .filter_map(|site| {
                self.economy
                    .builders
                    .members
                    .get(site)
                    .map(|ids| (site, ids))
            })
            .flat_map(|(&site, ids)| ids.iter().map(move |&id| (id, site)))
            .collect::<Vec<_>>();
        #[cfg(test)]
        COMPLETION_VISITS.with(|visits| visits.set(visits.get() + finished.len()));
        finished.sort_unstable_by_key(|&(id, _)| id);
        let mut remaining = BTreeMap::<EntityId, usize>::new();
        let mut queued = BTreeMap::<EntityId, usize>::new();
        for &(_, building) in &finished {
            *remaining.entry(building).or_default() += 1;
        }
        // Only a farm can retain a worker instead of following its queue.
        // Avoid scanning every segment of every wall on each completion.
        let staffing = completed
            .values()
            .any(|(_, kind, _)| *kind == BuildingKind::Farm);
        if staffing {
            for &(builder, _) in &finished {
                let targets = self.economy.builders[&builder]
                    .queue
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>();
                for target in targets {
                    *queued.entry(*target).or_default() += 1;
                }
            }
        }
        let mut staffed = std::collections::BTreeSet::new();
        for (builder, building) in finished {
            let (player, kind, footprint) = completed[&building];
            let helpers = remaining.get_mut(&building).unwrap();
            *helpers -= 1;
            if self.engineer_moves_on(builder, Some(kind), None) {
                touched.push(builder);
                continue;
            }
            let farm = kind == BuildingKind::Farm;
            let own = farm && *helpers > 0 && self.has_own_trade(builder, building);
            // The villager its owner sent to lay this farm works it, not a
            // helper, even while that one still has other orders to finish.
            let kept = farm && self.farm_kept(building, builder);
            // A Steward's builder goes back to the domain instead of working a
            // farm the Steward does not reach.
            let abroad = self.builds_abroad(builder, farm.then_some(footprint));
            let free_farm = farm
                // A manual gatherer on loan returns through after_building.
                && !self.economy.dispatch.lent.contains_key(&builder)
                && !own
                && !kept
                && !abroad
                && !staffed.contains(&building)
                && self
                    .economy
                    .gatherers
                    .occupied(super::super::gathering::WorkTarget::Farm(building), builder)
                    == 0;
            // Keep each queued order with at least one member of the crew.
            // A lone builder follows its queue before staffing the farm.
            if free_farm
                && self.economy.builders[&builder]
                    .queue
                    .iter()
                    .all(|target| queued[target] > 1)
            {
                staffed.insert(building);
                let targets = self.economy.builders[&builder]
                    .queue
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>();
                for target in targets {
                    *queued.get_mut(target).unwrap() -= 1;
                }
                self.finish_farm_builder(builder, player, building);
            } else if !self.next_queued_build(builder) {
                // Skip cancelled queue entries before deciding whether the
                // farmer is free. Other hands can carry on building.
                if free_farm {
                    staffed.insert(building);
                    self.finish_farm_builder(builder, player, building);
                } else if !(farm && !abroad && self.steward_controller(builder).is_some())
                    && self.continue_foundation(builder, Some(kind), None)
                {
                    if !own && !abroad {
                        self.remember_trade(builder, building, kind);
                    }
                } else if own {
                    self.resume_trade(builder);
                } else {
                    self.after_building(builder, player, building, kind, footprint);
                }
            }
            self.rest_after_building(builder);
            touched.push(builder);
        }
    }

    pub(in super::super) fn validate_build_queue(
        &self,
        builders: &[EntityId],
        targets: usize,
        queued: bool,
    ) -> Result<(), EconomyError> {
        if queued
            && builders.iter().any(|id| {
                let space = match self.economy.builders.get(id) {
                    Some(task) => queue_space(task.queue.len()),
                    None => queue_space(0) + 1, // The first target becomes active.
                };
                targets > space
            })
        {
            return Err(EconomyError::OrderTooLarge);
        }
        Ok(())
    }

    pub(in super::super) fn assign_build_orders(
        &mut self,
        builders: &[EntityId],
        targets: &[EntityId],
        queued: bool,
    ) -> bool {
        let mut any = false;
        for &builder in builders {
            if queued && let Some(task) = self.economy.builders.get_mut(&builder) {
                task.queue.extend_from_slice(targets);
                // One more order behind the farm does not take the farm away.
                let farm = self.kept_by(builder);
                self.player_override(builder);
                if let Some(farm) = farm {
                    self.remember_trade(builder, farm, BuildingKind::Farm);
                }
                // It was given work, not told to stay where it is.
                self.villager_took_job(builder);
                any = true;
            } else if self.assign_builders(&[builder], |_| targets[0])
                && let Some(task) = self.economy.builders.get_mut(&builder)
            {
                task.queue.extend_from_slice(&targets[1..]);
                any = true;
            }
        }
        if let [site] = targets {
            self.keep_farm(builders, *site);
        }
        any
    }

    /// A drag starts at the closest open segment. Finish the shorter
    /// side first, then the other side, before later Shift placements.
    pub(in super::super) fn assign_line(
        &mut self,
        builder: EntityId,
        ids: &[EntityId],
        open: &[usize],
        first: usize,
    ) -> bool {
        if !self.assign_builders(&[builder], |_| ids[first]) {
            return false;
        }
        let pivot = open.binary_search(&first).unwrap();
        let left = open[..pivot].iter().rev();
        let right = open[pivot + 1..].iter();
        let task = self.economy.builders.get_mut(&builder).unwrap();
        // Very long drags keep the normal queue bound. Beyond that the
        // spatial continuation search takes over at the end of the queue.
        let space = queue_space(task.queue.len());
        if left.len() <= right.len() {
            task.queue
                .extend(left.chain(right).take(space).map(|&i| ids[i]));
        } else {
            task.queue
                .extend(right.chain(left).take(space).map(|&i| ids[i]));
        }
        true
    }

    /// Missing, cancelled or already completed queue entries are discarded.
    /// A target whose path budget is spent stays assigned for bounded retries.
    pub(super) fn next_queued_build(&mut self, builder: EntityId) -> bool {
        let Some(mut task) = self.economy.builders.remove(&builder) else {
            self.release_builder(builder);
            return false;
        };
        self.nearest_shared(builder, task.building, &mut task.queue);
        let queue = task.queue;
        self.release_builder(builder);
        let Some(player) = self.unit(builder).map(|u| u.player) else {
            return false;
        };
        for (index, &target) in queue.iter().enumerate() {
            let Some(footprint) = self
                .building(target)
                .filter(|b| b.player == player && !b.is_complete())
                .map(|b| b.footprint)
            else {
                continue;
            };
            if self.foreign_foundation_blocker(target) {
                self.economy.dispatch.sites.entry(target).or_insert(None);
                continue;
            }
            if self.follow_build_order(builder, target, footprint, &queue[index + 1..]) {
                return true;
            }
        }
        false
    }

    /// A continuing builder is already released from its old task. Do not
    /// apply the Steward's guard against borrowing a loaded gatherer again.
    fn follow_build_order(
        &mut self,
        builder: EntityId,
        target: EntityId,
        footprint: TileRect,
        remaining: &[EntityId],
    ) -> bool {
        let walking = match self.approach_building(
            builder,
            footprint,
            0,
            self.room_for_direct_approach(builder, target, 1),
        ) {
            Err(crate::GameWorldError::Unreachable) => return false,
            result => result.is_ok(),
        };
        self.stop_stray_clock(builder);
        self.economy.builders.insert(
            builder,
            BuildTask {
                building: target,
                works_repair: false,
                attempts: u8::from(!walking),
                queue: remaining.to_vec(),
            },
        );
        if let Some(&index) = self.lookup.get(&builder) {
            self.units[index].state.task = UnitTask::Moving;
        }
        true
    }
}

impl GameWorld {
    /// The site of a builder without a job was finished by others or removed
    /// meanwhile. One that mended a Town Center does not turn to gathering.
    pub(in crate::game_world) fn build_on_from_closed(
        &mut self,
        player: PlayerId,
        builder: EntityId,
        site: EntityId,
    ) {
        let finished = self
            .building(site)
            .filter(|b| b.player == player && b.kind != BuildingKind::TownCenter)
            .map(|b| (b.kind, b.footprint));
        let Some((kind, footprint)) = finished else {
            self.leave_site(builder, site);
            return;
        };
        let farm = kind == BuildingKind::Farm;
        let own = farm && self.has_own_trade(builder, site);
        let abroad = self.builds_abroad(builder, farm.then_some(footprint));
        if !self.continue_foundation(builder, Some(kind), None) {
            self.after_building(builder, player, site, kind, footprint);
        } else if !own && !abroad {
            self.remember_trade(builder, site, kind);
        }
        self.rest_after_building(builder);
    }

    /// What a builder does next: farm its farm, gather beside a new camp,
    /// go back to the farm or camp it built before, or stand idle.
    pub(in super::super) fn after_building(
        &mut self,
        builder: EntityId,
        player: PlayerId,
        id: EntityId,
        kind: BuildingKind,
        footprint: TileRect,
    ) {
        // The admitted Steward pass restores borrowed workers under its order
        // budget, before choosing a new profession or helping another site.
        if self.steward_has_held_job(builder) {
            return;
        }
        let field = (kind == BuildingKind::Farm).then_some(footprint);
        let abroad = self.builds_abroad(builder, field);
        if self.steward_takes_back(builder) {
            return;
        }
        let hired = self.economy.dispatch.hired.remove(&builder);
        // A manual gatherer lent to construction goes back to its resource,
        // also one that a Vassal's works hired.
        if let Some((_, target)) = self.economy.dispatch.lent.remove(&builder)
            && self.return_to_job(player, builder, target)
        {
            return;
        }
        // Without a job of its own it returns to an office when the works
        // end, instead of idling wherever the site was.
        if hired && self.steward_take_in_released(builder) {
            return;
        }
        // The farm its owner sent it to lay comes before the work beside
        // whatever it helped with since.
        if self.has_own_trade(builder, id) && self.keeps_other_farm(builder, id) {
            self.resume_trade(builder);
            return;
        }
        let radius = super::super::VILLAGE_RULES.replacement_radius_tiles;
        if kind == BuildingKind::TownCenter {
            let Some(origin) = self.unit(builder).map(|u| u.position.tile_floor()) else {
                return;
            };
            let mut nodes = [
                ResourceKind::Food,
                ResourceKind::Wood,
                ResourceKind::Gold,
                ResourceKind::Stone,
            ]
            .into_iter()
            .filter_map(|resource| {
                self.nearest_resource_matching(origin, resource, radius, None, |node| {
                    self.walking_resource_reachable(builder, node.tile)
                })
            })
            .collect::<Vec<_>>();
            nodes.sort_unstable_by_key(|node| (distance_squared(origin, node.tile), node.id));
            for node in nodes {
                if self.issue_gather(player, builder, node.id).is_ok() {
                    return;
                }
            }
            self.resume_trade(builder);
            return;
        }
        let wanted: &[ResourceKind] = match kind {
            BuildingKind::LumberCamp => &[ResourceKind::Wood],
            BuildingKind::MiningCamp => &[ResourceKind::Gold, ResourceKind::Stone],
            BuildingKind::Mill => &[ResourceKind::Food],
            BuildingKind::Farm => {
                if !abroad && !self.farm_kept(id, builder) {
                    self.finish_farm_builder(builder, player, id);
                }
                // Another villager works it already, or is about to.
                if !self.economy.gatherers.contains_key(&builder)
                    && !self.economy.builders.contains_key(&builder)
                {
                    self.resume_trade(builder);
                }
                return;
            }
            _ => &[],
        };
        for resource in wanted {
            if let Some(node) =
                self.nearest_resource_matching(footprint.min, *resource, radius, None, |node| {
                    self.walking_resource_reachable(builder, node.tile)
                })
                && self.issue_gather(player, builder, node.id).is_ok()
            {
                return;
            }
        }
        self.resume_trade(builder);
    }
}
