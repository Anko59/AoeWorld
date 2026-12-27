use super::*;
use crate::STEWARD_RULES;

impl GameWorld {
    fn low_timber(&self, player: PlayerId) -> bool {
        self.player_economy(player)
            .is_some_and(|p| p.stockpile.wood < BuildingKind::Farm.rules().cost.wood)
    }

    /// The common retry is a deadline. An affordable field, an observer
    /// or a new building in the domain can release all waiting hands sooner.
    pub(super) fn market_due(&self, home: &super::super::Home) -> bool {
        home.labour.is_some_and(|(at, short)| {
            self.tick.0 >= at
                || (short && !self.low_timber(home.player))
                || self.vision.human_seats.contains(&home.player)
                || self.watched_tile(home.center.tile_floor())
        })
    }

    /// When the Town Center finishes the villager it is training: the Steward
    /// is there to queue the next, so a training center never waits idle for
    /// the 25 to 35 second housekeeping turn. One entry per center, no polling.
    fn training_turn(&self, home: &super::super::Home) -> u64 {
        let Some(center) = home.town_center.filter(|_| home.settings.training) else {
            return u64::MAX;
        };
        // The projected building: a sleeping queue accrues progress lazily.
        let Some(building) = self.building(center) else {
            return u64::MAX;
        };
        let housed = self
            .player_economy(building.player)
            .is_some_and(|p| p.population_used < p.population_cap);
        match building.production_queue.front() {
            // A queue that cannot advance (no housing, or finished and waiting
            // for room) has nothing to return for: the audit turn comes.
            Some(entry) if housed && entry.progress_ticks < entry.total_ticks => {
                self.tick.0 + entry.total_ticks - entry.progress_ticks
            }
            _ => u64::MAX,
        }
    }

    /// When an unseen AI town meets again: housekeeping (the watchdog, construction and new
    /// resource discovery) is spread over 25 to 35 seconds. A visit that left work for want of
    /// orders goes on as soon as in a watched town. What waits for something else is brought
    /// forward by it: a finished house or camp, a free villager, the wood in store.
    pub(super) fn next_audit(&self, id: EntityId, unfinished: bool) -> u64 {
        let pause = if unfinished {
            self.config.ticks(STEWARD_RULES.full_visit_ticks)
        } else {
            (25 + u64::from(id.0 % 11)) * u64::from(self.config.tick_hz)
        };
        self.tick.0 + pause
    }

    /// The work board closes between worker events in an unseen AI town, until `audit` at the
    /// latest. Keep promised job retries.
    pub(super) fn adjourn_town(&mut self, id: EntityId, audit: u64, wood_for: Option<u32>) {
        let seats = &self.vision.human_seats;
        if let Some(home) = self.economy.steward_homes.get_mut(&id) {
            home.wood_for = None;
            if home.unemployed.is_empty() {
                home.labour = None;
            }
        }
        let home = &self.economy.steward_homes[&id];
        if seats.is_empty()
            || seats.contains(&home.player)
            || home.walking.is_some()
            || !home.census_done
            || self.watched_tile(home.center.tile_floor())
        {
            return;
        }
        let deadline = home
            .unemployed
            .values()
            .filter(|u| u.retry_at > self.tick.0)
            .map(|u| u.retry_at)
            .min()
            .unwrap_or(audit)
            .min(audit)
            .min(self.training_turn(home));
        if deadline > home.visit_by {
            self.route_metrics.town_recesses += 1;
        }
        if let Some(h) = self.economy.steward_homes.get_mut(&id) {
            h.visit_by = deadline;
            h.council_at = audit;
            h.wood_for = wood_for;
        }
    }

    /// The final state of a changed worker, already fetched for publication.
    /// A stopped worker may need a new job even without a tile change.
    pub(crate) fn report_waiting_worker(&mut self, unit: &crate::GameUnit) {
        self.note_stray_idle(unit);
        if !matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
            || unit.hp == 0
            || unit.moving
            || unit.planning
            || !matches!(unit.task, crate::UnitTask::Idle | crate::UnitTask::Carrying)
            || self.vision.human_seats.is_empty()
            || self.vision.human_seats.contains(&unit.player)
            || self.economy.gatherers.contains_key(&unit.id)
            || self.economy.builders.contains_key(&unit.id)
        {
            return;
        }
        if let Some(id) = self.town_of(unit.id)
            && let Some(home) = self.economy.steward_homes.get_mut(&id)
            && home.walking.is_none()
            && home.visit_by > self.tick.0
            && !home.unemployed.contains_key(&unit.id)
        {
            self.route_metrics.town_recalls += 1;
            home.visit_by = self.tick.0;
        }
    }

    /// The Steward a villager works or lives under.
    fn town_of(&self, worker: EntityId) -> Option<EntityId> {
        let offices = &self.economy.stewards;
        let controlled = offices.controlled.get(&worker).map(|p| p.0);
        controlled.or_else(|| offices.member_of.get(&worker).and_then(|p| p.0))
    }

    /// The next house and the next villager wait for a finished house, new woodcutters for a
    /// finished camp: the builders' town, unseen until then, holds a full meeting now and not at
    /// its next audit. One meeting for each such building, and none for a field or a wall.
    pub(in crate::game_world) fn town_building_finished(&mut self, id: EntityId) {
        let Some(building) = self.economy.buildings.get(&id) else {
            return;
        };
        let (player, kind) = (building.player, building.kind);
        if self.vision.human_seats.is_empty()
            || self.vision.human_seats.contains(&player)
            || (self.housing_support(player, kind) == 0 && !kind.rules().accepts.contains(&true))
        {
            return;
        }
        let builder = self.economy.builders.first_assigned(id);
        let now = self.tick.0;
        if let Some(town) = builder.and_then(|builder| self.town_of(builder))
            && let Some(home) = self.economy.steward_homes.get_mut(&town)
            && home.walking.is_none()
            && home.council_at > now
        {
            self.route_metrics.town_recalls += 1;
            home.council_at = now;
            home.visit_by = home.visit_by.min(now);
        }
    }

    /// The villager looked for work in this domain once more and found none.
    #[cfg(test)]
    pub(crate) fn steward_note_search_in_vain(&mut self, id: EntityId, worker: EntityId) {
        let home = self.economy.steward_homes.get_mut(&id).unwrap();
        let entry = home.unemployed.entry(worker).or_default();
        entry.tries = entry.tries.saturating_add(1);
    }

    #[cfg(test)]
    pub(crate) fn steward_wants_visit(&self, id: EntityId) -> bool {
        let office = crate::OfficeId::new(id, crate::OfficeRank::Prefect);
        self.steward_visit_wanted(office, id)
    }

    /// Whether a villager walking to `dest` stopped or died: its turn is a
    /// visit, which claims the arrival or frees the slot.
    pub(super) fn steward_transfer_settled(&self, dest: EntityId) -> bool {
        self.economy.stewards.transfers.to(dest).any(|worker| {
            self.unit(worker).is_none_or(|u| {
                u.hp == 0 || (!u.moving && !u.planning && !self.office_transfer_held(u.id))
            })
        })
    }

    /// A transfer to a visited `dest` that ended: its villager died, or stopped
    /// outside the domain.
    pub(super) fn steward_transfer_over(&self, worker: EntityId, dest: EntityId) -> bool {
        self.unit(worker).is_none_or(|u| {
            u.hp == 0
                || (!u.moving
                    && !u.planning
                    && !self.office_transfer_held(u.id)
                    && !self.economy.steward_homes[&dest].owns(u.position))
        })
    }

    /// A due domain is visited when its full visit is due, its zone or census
    /// needs work, or one of its villagers or boats waits for work now; its
    /// other turns cost this look alone (#978).
    pub(super) fn steward_visit_wanted(&self, office: crate::OfficeId, id: EntityId) -> bool {
        let now = self.tick.0;
        let Some(home) = self.economy.steward_homes.get(&id) else {
            return true;
        };
        // A restored domain waits for its zone: visited before it, the Steward
        // would claim by distance alone and stop what the zone then takes away.
        let seats = &self.vision.human_seats;
        let radial = home.walking.is_none() && !seats.is_empty() && !seats.contains(&home.player);
        if radial
            && !home.census_done
            && home.visit_by == 0
            && self.realm_knows_map(home.player)
            && self
                .economy
                .walking
                .opens_later(now, self.config.tick_hz, id)
        {
            let at = home.center.tile_floor();
            let r = STEWARD_RULES.radius_tiles;
            if !self.watched_rect(aoe_core::TileRect::from_xywh(
                at.x - r,
                at.y - r,
                2 * r + 1,
                2 * r + 1,
            )) {
                return false;
            }
        }
        if !radial
            && self.economy.walking.staggering(now)
            && home.walking.is_none()
            && self
                .economy
                .walking
                .stewards
                .awaiting_first_look(home.player)
        {
            return false;
        }
        if now >= home.visit_by
            || home.walk_recheck
            || !home.census_done
            || self.market_due(home)
            || self.wood_has_come(home)
        {
            return true;
        }
        // The owner changed the domain's settings: they apply on this turn.
        if let Some(crate::Goal::Economy(settings)) = self
            .office(office)
            .and_then(|office| office.intent(now))
            .map(|intent| intent.goal)
            && settings != home.settings
        {
            return true;
        }
        // One dispatch at the regular full visit instead of probing the
        // entire workforce every second. Transfers and changes of orders
        // are still dealt with immediately.
        if radial && !self.watched_tile(home.center.tile_floor()) {
            return false;
        }
        // The watchdog's interval ran out for a busy worker without progress.
        // Once a visit marked it stalled, later checks wait for full visits:
        // a worker still queued for an approach or a drop-off stays past its
        // interval without anything new for the watchdog to do.
        let timeout =
            super::super::watchdog::STEWARD_STALL_SECONDS * u64::from(self.config.tick_hz);
        let stalls = |unit: &EntityId| {
            home.stalls
                .get(unit)
                .is_some_and(|stall| !stall.stalled && now.saturating_sub(stall.since) >= timeout)
        };
        if home.workers.iter().chain(&home.navy.ships).any(stalls) {
            return true;
        }
        let waits = |unit: EntityId| {
            if home.unemployed.get(&unit).is_some_and(|u| u.retry_at > now) {
                return false;
            }
            match self.unit(unit) {
                Some(u) if u.kind == UnitKind::FishingShip => {
                    u.hp > 0
                        && u.task == crate::UnitTask::Idle
                        && !u.moving
                        && !u.planning
                        && !self.economy.gatherers.contains_key(&unit)
                        && self.steward_controller(unit).is_none_or(|c| c == id)
                }
                Some(_) => self.steward_worker_idle(unit, id),
                None => false,
            }
        };
        home.workers
            .iter()
            .chain(&home.navy.ships)
            .chain(&home.members)
            .any(|&unit| waits(unit))
    }

    pub(super) fn steward_idle(
        &mut self,
        id: EntityId,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) -> Vec<EntityId> {
        let mut unemployed = Vec::new();
        if let Some(h) = self.economy.steward_homes.get_mut(&id) {
            h.lab.at = self.tick.0;
        }
        let mut misses = std::collections::BTreeMap::new();
        let now = self.tick.0;
        let period = self.config.ticks(STEWARD_RULES.period_ticks);
        let full_visit = self.config.ticks(STEWARD_RULES.full_visit_ticks);
        if let Some(home) = self.economy.steward_homes.get_mut(&id) {
            let units = &self.units;
            let lookup = &self.lookup;
            home.unemployed
                .retain(|worker, _| lookup.get(worker).is_some_and(|&i| units[i].state.hp > 0));
        }
        let offer = self.steward_offer(s);
        s.offer = Some(offer);
        let after = s.home.worker_after;
        let split = after.map_or(0, |id| s.units.partition_point(|u| u.id <= id));
        let ids: Vec<_> = s.units[split..]
            .iter()
            .chain(&s.units[..split])
            .map(|u| u.id)
            .collect();
        let bulk = self.steward_domain_unwatched(s);
        let mut searched = false;
        let mut refreshed = false;
        let mut offers = super::bulk::Offers::default();
        // A stale vacancy list is retired together. Only the neighbours
        // of a worker who actually tried every kind of work can share a
        // refusal. First attempts have a smaller radius. Cargo, interruptions and people in a
        // human town keep their own search. Never cache beyond this visit.
        let pool = bulk && s.home.walking.is_none() && !self.vision.human_seats.contains(&s.player);
        let home = &self.economy.steward_homes[&id];
        let due = self.market_due(home);
        let earlier = home.labour;
        let clearing = pool && self.realm_knows_map(s.player);
        let timber = self.low_timber(s.player);
        if due {
            if earlier.is_some_and(|(at, short)| at > now && short && !timber) {
                self.route_metrics.labour_wakes += 1;
            }
            self.route_metrics.labour_rounds += 1;
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                home.labour = None;
            }
        }
        let seconds = if earlier.is_none() {
            6 + u64::from(id.0 % 4)
        } else {
            23 + u64::from(id.0 % 9)
        };
        let retry_at = earlier
            .filter(|_| !due)
            .map_or(now + seconds * u64::from(self.config.tick_hz), |(at, _)| at);
        let mut empty = BTreeSet::new();
        for worker in ids {
            // large economy it changes on nearly every turn (#978).
            if self.economy.steward_homes[&id]
                .unemployed
                .get(&worker)
                .is_some_and(|u| {
                    if earlier.is_some_and(|(at, _)| at == u.retry_at) {
                        !due
                    } else {
                        !due && u.retry_at > now
                            && (u.offer == offer || now < u.tried_at + full_visit)
                    }
                })
            {
                continue;
            }
            if !self.steward_worker_idle(worker, id) {
                continue;
            }
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                home.worker_after = Some(worker);
            }
            s.avoid = self.economy.steward_homes[&id].stalls.get(&worker).copied();
            let span = self.steward_span("steward_job");
            let is_new = !self.economy.steward_homes[&id]
                .unemployed
                .contains_key(&worker);
            let retry = pool
                && s.avoid.is_none()
                && (!is_new || self.realm_knows_map(s.player))
                && !self.economy.steward_homes[&id]
                    .held_jobs
                    .contains_key(&worker);
            let block = retry
                .then(|| self.unit(worker))
                .flatten()
                .filter(|u| u.carried.is_none())
                .map(|u| {
                    let tile = u.position.tile_floor();
                    {
                        let width = if clearing {
                            32
                        } else if is_new {
                            8
                        } else {
                            16
                        };
                        (is_new, tile.x.div_euclid(width), tile.y.div_euclid(width))
                    }
                });
            s.trial = Default::default();
            let quick = if bulk && searched {
                self.steward_bulk_job(worker, s, budget, work, &mut refreshed, &mut offers)
            } else {
                searched = true;
                Some(None)
            };
            let job = match quick {
                Some(None) if block.is_some_and(|k| empty.contains(&k)) => {
                    if let Some(key) = block {
                        s.trial = misses[&key];
                    }
                    s.trial.shared = true;
                    if clearing {
                        self.route_metrics.labour_neighbours += 1;
                    }
                    if is_new {
                        self.route_metrics.first_surveys += 1;
                    } else {
                        self.route_metrics.shared_retries += 1;
                    }
                    None
                }
                Some(None) => {
                    offers = super::bulk::Offers::default();
                    s.plot_out_of_reach = false;
                    s.trial.full = true;
                    let result = self.steward_job(worker, s, budget, work);
                    self.route_metrics.job_searches += 1;
                    self.route_metrics.job_misses += u64::from(result.is_none());
                    if result.is_none()
                        && !s.plot_out_of_reach
                        && let Some(key) = block
                    {
                        misses.insert(key, s.trial);
                        empty.insert(key);
                    }
                    result
                }
                found => found.flatten(),
            };
            drop(span);
            s.avoid = None;
            self.lab_decision(worker, s, job.is_some());
            if let Some(kind) = job {
                s.forget_jobs();
                empty.clear();
                self.economy.stewards.relocated.remove(&worker);
                if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                    home.unemployed.remove(&worker);
                    // A different worksite gets its own progress interval.
                    // Keep the failed site's avoidance memory and strikes.
                    if let Some(stall) = home.stalls.get_mut(&worker)
                        && stall.stalled
                        && let Some(failed) = stall.avoid_tile
                        && let Some(task) = self.economy.gatherers.get(&worker)
                        && task.tile != failed
                    {
                        stall.stalled = false;
                        stall.since = now;
                    }
                }
                self.claim_steward_worker(id, worker, kind);
                changed.push(worker);
            } else {
                let closed_in =
                    self.realm_knows_map(s.player) && self.steward_closed_in(id, worker);
                if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                    let entry = home.unemployed.entry(worker).or_default();
                    entry.closed_in = closed_in;
                    entry.tries = entry.tries.saturating_add(1);
                    if clearing && block.is_some() {
                        entry.retry_at = retry_at;
                        home.labour = Some((retry_at, timber));
                        self.route_metrics.labour_waits += 1;
                    } else {
                        entry.retry_at = now + (period << (entry.tries - 1).min(5));
                    }
                    entry.offer = offer;
                    entry.tried_at = now;
                }
                // The search ran and found no work for this villager here.
                unemployed.push(worker);
            }
        }
        unemployed
    }
}
