//! Restore pending player intent after all current jobs have been reissued.
use super::{GameWorld, RestoreReport, UnitRecord, WorldSnapshot};
use crate::game_world::IdList;
use aoe_core::EntityId;

mod kept;
pub(crate) use kept::SavedLabour;

impl GameWorld {
    pub(super) fn snapshot_pending_moves(
        &self,
        id: EntityId,
    ) -> Vec<(aoe_core::WorldPosition, bool)> {
        if let Some(army) = self.economy.captains.armies.get(&id)
            && army.owner_march.is_some()
        {
            return army.waypoints.iter().copied().collect();
        }
        self.move_queues.get(&id).map_or_else(Vec::new, |q| {
            q.pending.iter().map(|marker| marker.leg()).collect()
        })
    }

    /// Orders units back to what they were doing, through the ordinary order
    /// paths. Invalid targets can still leave a delivery or march to finish.
    pub(super) fn resume_jobs(&mut self, snapshot: &WorldSnapshot, report: &mut RestoreReport) {
        let mut grouped = std::collections::BTreeSet::new();
        let mut failed_orders = IdList::new();
        for group in &snapshot.formations {
            if group.pace_limit.is_some_and(|(n, d)| n == 0 || d == 0) {
                continue;
            }
            let members: Vec<EntityId> = group
                .members
                .iter()
                .copied()
                .filter(|id| {
                    self.lookup.contains_key(id) && self.unit(*id).is_some_and(|u| u.hp > 0)
                })
                .collect();
            let Some(player) = members
                .first()
                .and_then(|id| self.unit(*id))
                .map(|u| u.player)
            else {
                continue;
            };
            let leader = members[0];
            let supplied = self.use_saved_route(
                leader,
                group.route.as_ref().map(|route| &route.ahead),
                group.route.as_ref().map(|_| group.destination),
            );
            let moved = self
                .issue_formation_move(
                    player,
                    &members,
                    group.form,
                    group.destination,
                    false,
                    group.attack_move,
                )
                .is_ok();
            if self.finish_saved_route(leader, supplied)
                && let Some(route) = &group.route
            {
                self.restore_formation_corridor(leader, route);
            }
            if moved && let Some(pace) = group.pace_limit {
                let _ = self.issue_formation_pace(player, members[0], Some(pace));
            }
            // Each queued waypoint keeps its own attack-move flag.
            for &(at, attack_move) in &group.queue {
                let _ =
                    self.issue_formation_move(player, &members, group.form, at, true, attack_move);
            }
            if moved {
                grouped.extend(members);
                report.formations += 1;
            }
        }
        for record in &snapshot.units {
            let (id, player) = (record.unit.id, record.unit.player);
            if record.management.is_some() && self.restore_management(record) {
                report.managers += 1;
            }
            if record.garrison_in.is_some() || record.embarked_in.is_some() || steward_order(record)
            {
                continue;
            }
            let supplied = self.use_saved_route(id, record.route.as_ref(), None);
            self.order_diagnostics.restoring_trip =
                record.gather.trip().map(|(_, short)| (id, short));
            let result = if let Some(building) = record.garrison_order {
                let result = self.issue_garrison(player, id, building);
                if result.is_ok() && record.shelter_intent != Default::default() {
                    self.economy
                        .shelter_intents
                        .insert(id, record.shelter_intent);
                }
                result
            } else if let Some(prey) = record.hunt.filter(|&prey| self.animal(prey).is_some()) {
                // Before the gather site: one who cuts a carcass has no node there.
                let result = self.issue_hunt(player, &[id], prey);
                self.restore_hunting_swing(id, record.swing_started);
                result
            } else if let Some((super::super::economy::DELIVERY_ONLY, Some(to))) =
                record.gather.site()
            {
                self.issue_drop_off(player, id, to)
            } else if let Some((_, Some(farm))) = record.gather.site() {
                self.issue_farm(player, id, farm)
            } else if let Some((node, None)) = record.gather.site() {
                if node == super::super::economy::DELIVERY_ONLY {
                    self.issue_cargo_return(id)
                } else {
                    let job = self.issue_gather(player, id, node);
                    // The last load can be en route after the tree, mine
                    // or food source is exhausted. Preserve the refusal
                    // and let this villager finish the paid-for trip home.
                    if matches!(
                        &job,
                        Err(crate::EconomyError::InvalidResource
                            | crate::EconomyError::ResourceFull
                            | crate::EconomyError::Movement(crate::GameWorldError::Unreachable))
                    ) && record.unit.carried.is_some()
                    {
                        let _ = self.issue_cargo_return(id);
                    }
                    job
                }
            } else if let Some((building, works_repair)) = record.build {
                let result = self.issue_construct(player, &[id], building);
                if result.is_ok()
                    && works_repair
                    && let Some(task) = self.economy.builders.get_mut(&id)
                {
                    task.works_repair = true;
                }
                self.restore_build_queue(record, result)
            } else if let Some(target) = record.unit.attack_target {
                let result = self.issue_attack_in_combat_phase(player, id, target);
                if result.is_ok() && !grouped.contains(&id) {
                    self.resume_pursuit(record, target);
                }
                let resume = record
                    .scalar_attack_move
                    .filter(|&at| self.config.valid_map_position(at))
                    .map(|at| {
                        super::super::formation::Resume::new(
                            at,
                            crate::MovementWaypoint::individual(at, true),
                        )
                    });
                if let Some(attack) = self.combat.attackers.get_mut(&id) {
                    attack.resume = resume;
                    attack.swing_started = record.swing_started.unwrap_or(0).min(self.tick.0);
                } else if matches!(&result, Err(crate::EconomyError::InvalidTarget))
                    && let Some(resume) = resume
                    && !grouped.contains(&id)
                {
                    // Same hand-off as end_attack. A dead, allied or hidden
                    // target cannot be pursued. The original march survives.
                    self.combat.resuming.insert(id, resume);
                } else if result.is_err() {
                    // No attack is left to end, so its queue starts here.
                    failed_orders.insert(id);
                }
                result
            } else if let Some(at) = record.scalar_attack_move {
                self.issue_attack_move(id, at).map(|_| ())
            } else if record.unit.auto_scout {
                // Plan again from the restored position and explored terrain.
                self.issue_auto_scout(player, id, true)
            } else if let Some(at) = record.move_to.filter(|_| !grouped.contains(&id))
                && self
                    .economy
                    .captains
                    .armies
                    .get(&id)
                    .is_none_or(|army| army.owner_march.is_none())
            {
                let moved = if record.trip.is_some() {
                    self.issue_trip_move(id, at)
                } else {
                    self.issue_move(id, at)
                };
                let result = moved.map(|_| ()).map_err(crate::EconomyError::Movement);
                if result.is_err() {
                    failed_orders.insert(id);
                }
                result
            } else {
                self.order_diagnostics.restoring_trip = None;
                self.finish_saved_route(id, supplied);
                continue;
            };
            self.order_diagnostics.restoring_trip = None;
            if result.is_ok()
                && let Some((load, _)) = record.gather.trip()
            {
                self.resume_timed_load(id, load);
            }
            // A refused job can still walk its last load home (above).
            if self.movement_order(id).is_some()
                && let Some((trip, to)) = record.trip.zip(record.move_to)
            {
                self.restore_commute(id, trip, to);
            }
            self.finish_saved_route(id, supplied);
            match result {
                Ok(()) => report.jobs_resumed += 1,
                Err(_) => {
                    report.jobs_lost += 1;
                }
            }
        }
        // Last, so a Steward that was waiting beside a full Town Center takes
        // no place from anyone who held one.
        for record in snapshot.units.iter().filter(|r| steward_order(r)) {
            let (id, player) = (record.unit.id, record.unit.player);
            let Some(building) = record.garrison_order else {
                continue;
            };
            let supplied = self.use_saved_route(id, record.route.as_ref(), None);
            match self.send_steward_home(player, id, building) {
                Ok(()) => report.jobs_resumed += 1,
                Err(_) => report.jobs_lost += 1,
            }
            self.finish_saved_route(id, supplied);
        }
        self.restore_player_queues(&snapshot.units, &failed_orders);
        for record in &snapshot.units {
            if let Some(patrol) = record
                .patrol
                .filter(|points| points.iter().all(|&at| self.config.valid_map_position(at)))
                && self.unit(record.unit.id).is_some_and(|u| u.hp > 0)
            {
                self.combat.patrols.insert(record.unit.id, patrol);
            }
        }
        let posted = snapshot.units.iter().filter(|record| {
            record.unit.kind == crate::UnitKind::Villager && record.captain_order_tick.is_some()
        });
        self.recall_restored_villagers(posted.map(|record| record.unit.id));
    }

    /// The foundations behind the current one. When that one is refused, the
    /// first of them that is accepted takes its place.
    fn restore_build_queue(
        &mut self,
        record: &UnitRecord,
        mut current: Result<(), crate::EconomyError>,
    ) -> Result<(), crate::EconomyError> {
        let (id, player) = (record.unit.id, record.unit.player);
        let mut rest = record.build_queue.as_slice();
        while current.is_err()
            && let Some((&next, behind)) = rest.split_first()
        {
            current = self.issue_construct(player, &[id], next);
            rest = behind;
        }
        if let Some(task) = self.economy.builders.get_mut(&id) {
            task.queue.extend_from_slice(rest);
        }
        current
    }

    /// An accepted attack which was still closing when the game was saved.
    /// Keep a committed leg if it still leads into weapon range. Recover
    /// the asynchronous search clocks of field troops instead of making
    /// every army in the world solve for a firing tile on the first tick.
    fn resume_pursuit(&mut self, record: &UnitRecord, target: EntityId) -> Option<()> {
        let id = record.unit.id;
        let now = self.tick.0;
        if self.combat.attackers.get(&id)?.repath_tick > now {
            return None;
        }
        let unit = self.unit(id)?;
        let player = unit.player;
        let goal = self.attack_goal(target, player)?;
        let (min, range) = self.native_attack_ranges(player, &self.unit_state_stats(&unit));
        if goal.distance_squared(unit.position) <= range * range {
            return Some(());
        }
        let walked = self.saved_route_for(id, false).is_some_and(|route| {
            route.origin == unit.position
                && Some(route.destination) == record.move_to
                && (min * min..=range * range).contains(&goal.distance_squared(route.destination))
        }) && record
            .move_to
            .is_some_and(|at| self.issue_task_move(id, at).is_ok());
        // A person keeps immediate control. Field troops without a leg get
        // a turn within one normal repath period. Only a retained approach
        // to an immobile building can use a longer offscreen cycle.
        if !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&player)
            && !self.watched_tile(unit.position.tile_floor())
        {
            let period = if walked {
                self.approach_period(player, unit.position, goal)
            } else {
                self.repath_ticks().max(1)
            };
            let phase = (u64::from(id.0.wrapping_mul(2654435761)) * period) >> 32;
            self.combat.attackers.get_mut(&id)?.repath_tick = now + 1 + phase;
        }
        Some(())
    }

    pub(super) fn restore_player_queues(&mut self, records: &[UnitRecord], failed_orders: &IdList) {
        // A unit can retain pending player legs behind a formation or combat
        // job. Appending through issue_queued_move could instead start a new
        // leg immediately when it has no current movement route.
        for record in records {
            let id = record.unit.id;
            if record.queue.is_empty()
                || self.unit(id).is_none_or(|u| u.hp == 0)
                || self.embarked(id)
            {
                continue;
            }
            if let Some(army) = self.economy.captains.armies.get_mut(&id)
                && army.owner_march.is_some()
            {
                army.waypoints.extend(
                    record
                        .queue
                        .iter()
                        .copied()
                        .take(Self::move_queue_width() - 1),
                );
                continue;
            }
            let occupied = self.formation_waypoints(id).map_or_else(
                || usize::from(self.movement_order(id).is_some()),
                |destinations| destinations.len(),
            );
            let available = Self::move_queue_width().saturating_sub(occupied.max(1));
            if available == 0 {
                continue;
            }
            let mut queue = crate::game_world::PlayerMoveQueue::default();
            queue
                .pending
                .extend(
                    record
                        .queue
                        .iter()
                        .take(available)
                        .map(|&(position, attack_move)| {
                            crate::game_world::MovementWaypoint::individual(position, attack_move)
                        }),
                );
            self.player_override(id);
            self.move_queues.insert(id, queue);
            // Only a refused move or attack needs this recovery: successful
            // attack, gather and other jobs must retain their current intent.
            // Captains retry their manager's current intent through decisions.
            if failed_orders.contains(&id) && !self.economy.captains.armies.contains_key(&id) {
                self.resume_queued_moves(&mut [id]);
            }
        }
    }
}

impl GameWorld {
    /// An impact can refer directly to the ID of an individual soldier.
    /// Keep these checks and the installation of the files together.
    pub(super) fn restore_combatants(
        &mut self,
        snapshot: &mut WorldSnapshot,
        report: &mut RestoreReport,
    ) -> Result<(), super::SnapshotError> {
        use super::{Management, SnapshotError};
        use std::mem::take;
        self.combat.hp_quarters = take(&mut snapshot.hp_quarters);
        self.combat.next_projectile = snapshot.next_projectile;
        for &p in &snapshot.projectiles {
            self.combat.impacts.insert((p.impact, p.id));
            self.combat.projectiles.insert(p.id, p);
        }
        if report.units_lost + report.buildings_lost > 0 {
            return Err(SnapshotError::Unplaced {
                units: report.units_lost,
                buildings: report.buildings_lost,
            });
        }
        let mut used = vec![false; self.next_entity_id as usize];
        for record in &mut snapshot.units {
            if let Some(Management::Ranks { size, soldiers }) = &mut record.management {
                let u = record.unit;
                if !(2..=256).contains(size)
                    || soldiers.len() >= 256
                    || self.ranks.size > 0 && self.ranks.size != *size
                    || !self.ranks_eligible(&u)
                    || self.ranks.count(u.id) > 0
                    || soldiers.iter().any(|s| {
                        u64::from(s.id.0) >= self.next_entity_id
                            || self.combat.hp_quarters[s.id.0 as usize] >= 4
                            || std::mem::replace(&mut used[s.id.0 as usize], true)
                            || self.lookup.contains_key(&s.id)
                            || self.economy.buildings.contains_key(&s.id)
                            || self.animal(s.id).is_some()
                    })
                {
                    return Err(SnapshotError::Soldiers);
                }
                self.ranks.size = *size;
                report.units += soldiers.len();
                self.change_unit_census(u.player, None, Some(u.kind), soldiers.len() as u32);
                // The validated followers occupy company places even before
                // anyone looks at this file and it deploys.
                if let Some(captain) = self.captain_of(u.id) {
                    for soldier in soldiers.iter() {
                        self.claim_captain_unit(captain, soldier.project(u));
                    }
                }
                self.ranks.put(u.id, take(soldiers));
                if self.ranks.injured(u.id) {
                    self.note_wounded(u.player, u.id);
                }
            }
        }
        Ok(())
    }
}

/// A Steward on its way into a building, or waiting beside it.
fn steward_order(record: &UnitRecord) -> bool {
    record.unit.kind == crate::UnitKind::Steward
        && record.garrison_order.is_some()
        && record.garrison_in.is_none()
        && record.embarked_in.is_none()
}
