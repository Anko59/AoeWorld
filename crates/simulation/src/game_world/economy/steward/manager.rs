mod idle;

use super::{StewardStatus, StewardWait, StewardWork, rules::Budget, snapshot::Snapshot};
use crate::{BuildingKind, GameWorld, UnitKind, VILLAGE_RULES};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, WorldPosition};
use std::collections::{BTreeMap, BTreeSet};

/// A point just outside the TownCenter footprint, on the side facing `from`. The
/// TownCenter centre itself lies inside its own footprint and cannot be walked to.
fn arrival_point(center: WorldPosition, from: WorldPosition) -> WorldPosition {
    let step = |d: i32| d.signum() * 3 * FIXED_SUBUNITS_PER_TILE;
    WorldPosition::new(
        center.x + step(from.x - center.x),
        center.y + step(from.y - center.y),
    )
}

/// Squared distance between two world positions, in integer subunits.
fn dist2(a: WorldPosition, b: WorldPosition) -> i64 {
    let dx = i64::from(a.x) - i64::from(b.x);
    let dy = i64::from(a.y) - i64::from(b.y);
    dx * dx + dy * dy
}

impl GameWorld {
    /// A probe run's row 4 (`UnwatchedProbe::NoEconomy`): the Steward of a
    /// domain no person watches is not visited.
    fn steward_domain_stops(&self, id: EntityId) -> bool {
        let Some(home) = self.economy.steward_homes.get(&id) else {
            return false;
        };
        let center = home.center.tile_floor();
        let r = super::rules::STEWARD_RULES.radius_tiles;
        self.unwatched_land_stops(aoe_core::TileRect::from_xywh(
            center.x - r,
            center.y - r,
            2 * r + 1,
            2 * r + 1,
        ))
    }

    pub(crate) fn advance_stewards(&mut self, changed: &mut Vec<EntityId>) {
        let span = self.steward_span("steward_walk");
        self.refresh_steward_walk();
        drop(span);
        let span = self.steward_span("steward_members");
        self.steward_track_members();
        drop(span);
        let mut work = StewardWork::default();
        let due = self
            .economy
            .offices
            .due(crate::OfficeRank::Prefect, self.tick.0);
        let settled = self.steward_settled_transfers();
        let seated: Vec<_> = due
            .into_iter()
            .filter_map(|id| Some((id, self.office(id)?.holder?)))
            .filter(|&(office, holder)| {
                settled.contains(&holder) || self.steward_visit_wanted(office, holder)
            })
            .collect();
        let ids: Vec<_> = seated.iter().map(|(_, holder)| *holder).collect();
        if ids.is_empty() {
            self.economy.stewards.work = work;
            return;
        }
        // A departure reserves its slot until arrival, even when the destination
        // is not among this pass's admitted domains. A transfer is settled on
        // its destination's visit: that domain claims or drops it then.
        let span = self.steward_span("steward_transfers");
        let visited: BTreeSet<_> = ids.iter().copied().collect();
        let finished: Vec<_> = self
            .economy
            .stewards
            .transfers
            .iter()
            .filter(|(worker, dest)| {
                !self.active_steward(**dest)
                    || (visited.contains(*dest)
                        && self.unit(**worker).is_none_or(|u| {
                            u.hp == 0
                                || (!u.moving
                                    && !u.planning
                                    && !self.economy.steward_homes[dest].owns(u.position))
                        }))
            })
            .map(|(worker, _)| *worker)
            .collect();
        for worker in finished {
            self.economy.stewards.transfers.remove(&worker);
        }
        self.steward_arrivals(&visited, changed);
        let mut incoming = BTreeMap::new();
        for dest in self.economy.stewards.transfers.values() {
            *incoming.entry(*dest).or_default() += 1;
        }
        drop(span);
        let span = self.steward_span("steward_regions");
        self.steward_prepare_regions(&ids);
        drop(span);
        let mut preparing = Vec::new();
        let visit_by = self.tick.0 + self.config.ticks(crate::STEWARD_RULES.full_visit_ticks);
        for (office, id) in seated {
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                home.visit_by = visit_by;
            }
            if !self.active_steward(id) {
                self.set_steward_town_center(id, None);
                continue;
            }
            if self.steward_domain_stops(id) {
                continue;
            }
            if let Some(crate::Goal::Economy(settings)) = self
                .office(office)
                .and_then(|office| office.intent(self.tick.0))
                .map(|intent| intent.goal)
                && let Some(home) = self.economy.steward_homes.get_mut(&id)
            {
                home.settings = settings;
            }
            let span = self.steward_span("steward_release");
            self.economy.stewards.visiting = self.economy.steward_homes[&id]
                .town_center
                .and_then(|c| self.economy.buildings.get(&c))
                .map(|b| (id, b.player));
            let workers: Vec<_> = self.economy.steward_homes[&id]
                .workers
                .iter()
                .chain(self.economy.steward_homes[&id].navy.ships.iter())
                .copied()
                .collect();
            for worker in workers {
                if self.steward_controller(worker) != Some(id) {
                    self.release_steward_worker(worker);
                }
            }
            self.economy.stewards.visiting = None;
            self.recheck_steward_walk(id, changed);
            drop(span);
            if let Some(view) = self.steward_prepare_view(id, &mut work) {
                preparing.push(view);
            }
        }
        let span = self.steward_span("steward_snapshot");
        let views = crate::game_world::office::worker::map_due(&preparing, |view| {
            self.steward_read_view(view)
        });
        drop(span);
        // Count each live queue once for the whole batch. A Prefect's accepted
        // orders add to that realm's count before the next office applies.
        let mut queued = BTreeMap::<_, usize>::new();
        if !views.is_empty() {
            for building in self
                .economy
                .active_training
                .union(&self.economy.active_research)
                .filter_map(|id| self.economy.buildings.get(id))
            {
                *queued.entry(building.player).or_default() += building.queued_units().count();
            }
        }
        for view in views {
            let orders_before = work.orders;
            let Some(mut snapshot) = self.steward_apply_view(view, &mut work) else {
                continue;
            };
            snapshot.global_queued = queued.get(&snapshot.player).copied().unwrap_or_default();
            let id = snapshot.steward;
            work.domains += 1;
            let mut budget = Budget::default();
            self.economy.stewards.ordering = Some(id);
            self.economy.stewards.visiting = Some((id, snapshot.player));
            // Villagers above the owner's cap walk to a Steward with room first.
            let cap = self.economy.steward_homes[&id].cap();
            let excess: Vec<_> = self.economy.steward_homes[&id]
                .workers
                .iter()
                .copied()
                .skip(cap)
                .collect();
            let span = self.steward_span("steward_send_away");
            self.steward_send_away(id, &excess, &mut budget, &mut work, &mut incoming, changed);
            drop(span);
            let span = self.steward_span("steward_adopt");
            self.steward_adopt(&snapshot);
            drop(span);
            let span = self.steward_span("steward_watchdog");
            self.steward_watchdog(&snapshot, changed);
            drop(span);
            // Retain discovery progress even when all workers are productive.
            let discover = self.steward_needs_discovery(&snapshot);
            // One bounded sweep also finds coastal work when land workers are busy.
            let span = self.steward_span("steward_discover");
            self.steward_discover(&mut snapshot, &mut budget, &mut work);
            drop(span);
            let span = self.steward_span("steward_navy");
            self.steward_navy(&mut snapshot, &mut budget, &mut work, changed);
            drop(span);
            let span = self.steward_span("steward_support");
            let wait = self.steward_train(&mut snapshot, &mut budget, &mut work);
            self.steward_house_for_busy(&mut snapshot, &mut budget, &mut work, changed);
            self.steward_reseeds(&snapshot, &mut budget, &mut work);
            drop(span);
            let span = self.steward_span("steward_rebalance");
            self.steward_rebalance(&mut snapshot, &mut budget, &mut work, changed);
            drop(span);
            let span = self.steward_span("steward_idle");
            let unemployed = self.steward_idle(id, &mut snapshot, &mut budget, &mut work, changed);
            drop(span);
            let span = self.steward_span("steward_farms");
            self.steward_refresh_farms(&mut snapshot, &mut budget, &mut work, changed);
            drop(span);
            let span = self.steward_span("steward_wood");
            self.steward_refresh_wood(&mut snapshot, &mut budget, &mut work);
            drop(span);
            let span = self.steward_span("steward_retire");
            self.steward_retire_lumber_camp(&mut snapshot, &mut budget, &mut work);
            drop(span);
            let span = self.steward_span("steward_relocate");
            // Each idle villager this visit found no work for funds one more
            // block of discovery: the sweep follows demand, not a fixed count.
            for _ in 0..if discover { unemployed.len() } else { 0 } {
                if !self.steward_discover(&mut snapshot, &mut budget, &mut work) {
                    break;
                }
            }
            // Idle villagers this plot failed to employ twice go where a
            // Steward has room. A villager already relocated for want of work
            // stays until it works again: two domains without work must not
            // pass it back and forth.
            let home = &self.economy.steward_homes[&id];
            let relocated = &self.economy.stewards.relocated;
            let leaving: Vec<_> = unemployed
                .iter()
                .copied()
                .filter(|worker| {
                    home.unemployed.get(worker).is_some_and(|u| u.tries >= 2)
                        && !relocated.contains(worker)
                })
                .collect();
            let sent = self.steward_send_away(
                id,
                &leaving,
                &mut budget,
                &mut work,
                &mut incoming,
                changed,
            );
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                for worker in &sent {
                    home.unemployed.remove(worker);
                }
            }
            self.economy.stewards.relocated.extend(sent);
            drop(span);
            queued.insert(snapshot.player, snapshot.global_queued);
            self.steward_publish_status(id, snapshot.villagers, wait);
            self.economy.stewards.ordering = None;
            self.economy.stewards.visiting = None;
            self.publish_prefect_report(id, (work.orders - orders_before) as u64);
        }
        self.record_order_decisions(work.orders as u64);
        self.economy.stewards.work = work;
    }
    /// A transferred villager that stopped inside its destination belongs to
    /// it on arrival, even when that domain filled while it walked (#1021):
    /// the destination then manages it like any villager above its cap and
    /// sends it on to a Steward with room, instead of leaving it unmanaged.
    fn steward_arrivals(&mut self, visited: &BTreeSet<EntityId>, changed: &mut Vec<EntityId>) {
        let arrived: Vec<_> = self
            .economy
            .stewards
            .transfers
            .iter()
            .filter(|(worker, dest)| {
                visited.contains(*dest)
                    && self.unit(**worker).is_some_and(|u| {
                        !u.moving
                            && !u.planning
                            && self.economy.steward_homes[dest].owns(u.position)
                    })
            })
            .map(|(worker, dest)| (*worker, *dest))
            .collect();
        for (worker, dest) in arrived {
            self.economy.stewards.manual.remove(&worker);
            let kind = self
                .gathering_kind(worker)
                .unwrap_or(aoe_map::ResourceKind::Food);
            self.claim_steward_arrival(dest, worker, kind);
            changed.push(worker);
        }
    }
    /// Mirror the status into the TownCenter's occupant record, so a changed status
    /// reaches the owner like any other building change.
    fn steward_publish_status(&mut self, id: EntityId, residents: usize, wait: StewardWait) {
        let Some(home) = self.economy.steward_homes.get_mut(&id) else {
            return;
        };
        home.status = StewardStatus {
            settings: home.settings,
            managed: home.workers.len() as u16,
            residents: residents.min(usize::from(u16::MAX)) as u16,
            wait,
        };
        let Some(town_center) = home.town_center else {
            return;
        };
        let status = home.status;
        if let Some(entry) = self
            .building_mut(town_center)
            .and_then(|b| b.garrison.iter_mut().find(|g| g.unit.id == id))
            && entry.steward != Some(status)
        {
            entry.steward = Some(status);
        }
    }
    fn steward_train(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> StewardWait {
        if !s.home.settings.training {
            return StewardWait::Paused;
        }
        if !s.complete {
            return StewardWait::Census;
        }
        let mut wait = StewardWait::NoTownCenter;
        for b in &s.buildings {
            if s.villagers + s.queued >= s.home.cap() {
                return StewardWait::Full;
            }
            if b.kind != BuildingKind::TownCenter
                || !b.is_complete()
                || !s.home.covers(b.footprint, 1)
                || b.rally_point.is_some_and(|r| !s.home.owns(r.position))
            {
                continue;
            }
            wait = StewardWait::Growing;
            if !b.production_queue.is_empty() {
                continue;
            }
            let Some(p) = self.player_economy(s.player) else {
                break;
            };
            if p.stockpile.food < VILLAGE_RULES.villager_food_cost {
                wait = StewardWait::Food;
                break;
            }
            if p.population_used as usize + s.global_queued >= p.population_cap as usize {
                wait = StewardWait::Population;
                break;
            }
            if !budget.support_available() {
                break;
            }
            budget.order(work);
            if self.issue_train(s.player, b.id, UnitKind::Villager).is_ok() {
                s.queued += 1;
                s.global_queued += 1;
            }
        }
        if s.villagers + s.queued >= s.home.cap() {
            return StewardWait::Full;
        }
        wait
    }
    /// Moves villagers to the nearest other active Steward of the same player
    /// that has room (including reservations for travelling arrivals). A worker that
    /// cannot be sent stays where it is.
    fn steward_send_away(
        &mut self,
        from: EntityId,
        workers: &[EntityId],
        budget: &mut Budget,
        work: &mut StewardWork,
        incoming: &mut BTreeMap<EntityId, usize>,
        changed: &mut Vec<EntityId>,
    ) -> Vec<EntityId> {
        let mut sent = Vec::new();
        let Some(player) = self.economy.steward_homes.get(&from).map(|h| h.player) else {
            return sent;
        };
        for &worker in workers {
            let Some(at) = self.unit(worker).map(|u| u.position) else {
                continue;
            };
            let Some((dest, center)) = self.steward_with_room(player, from, at, incoming) else {
                break;
            };
            // Office mode: no person sees either end, so it stays and works
            // here, or idles, rather than walk across the land.
            if self.office_keeps_walker(worker, center.tile_floor()) {
                continue;
            }
            budget.order(work);
            if !matches!(self.issue_move(worker, center), Ok(true)) {
                continue;
            }
            self.release_steward_worker(worker);
            // Manual: the source domain must not re-adopt it while it walks there.
            self.economy.stewards.manual.insert(worker);
            self.economy.stewards.transfers.insert(worker, dest);
            *incoming.entry(dest).or_default() += 1;
            changed.push(worker);
            sent.push(worker);
        }
        sent
    }
    fn steward_with_room(
        &self,
        player: PlayerId,
        from: EntityId,
        at: WorldPosition,
        incoming: &BTreeMap<EntityId, usize>,
    ) -> Option<(EntityId, WorldPosition)> {
        self.economy
            .stewards
            .by_player
            .get(&player)?
            .iter()
            .filter(|(id, _)| **id != from)
            .filter_map(|(id, center)| {
                let home = self.economy.steward_homes.get(id)?;
                let load = home.workers.len() + incoming.get(id).copied().unwrap_or(0);
                (load < home.cap()).then_some((dist2(*center, at), *id, *center))
            })
            .min_by_key(|(d, id, _)| (*d, *id))
            .map(|(_, id, center)| (id, arrival_point(center, at)))
    }
    fn steward_reseeds(&mut self, s: &Snapshot, budget: &mut Budget, work: &mut StewardWork) {
        if !s.units.iter().any(|u| {
            self.steward_controller(u.id).is_some()
                && self
                    .economy
                    .gatherers
                    .get(&u.id)
                    .is_some_and(|t| t.farm.is_some())
        }) {
            return;
        }
        for b in &s.buildings {
            if b.kind != BuildingKind::Mill || !b.is_complete() || b.farm_reseeds >= 2 {
                continue;
            }
            if self
                .player_economy(s.player)
                .is_none_or(|p| p.stockpile.wood < BuildingKind::Farm.rules().cost.wood)
            {
                break;
            }
            if !budget.support_available() {
                break;
            }
            budget.order(work);
            let _ = self.issue_farm_reseed(s.player, b.id, true);
        }
    }
    fn steward_refresh_wood(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) {
        if !budget.support_available() {
            return;
        }
        let targets: Vec<_> = s
            .units
            .iter()
            .filter_map(|u| {
                let task = self.economy.gatherers.get(&u.id)?;
                (self.steward_controller(u.id) == Some(s.steward)
                    && task.kind == aoe_map::ResourceKind::Wood
                    && u.carried.is_none())
                .then_some((u.id, task.tile))
            })
            .collect();
        for (worker, tile) in targets {
            if !s.buildings.iter().any(|b| {
                b.kind.accepts(aoe_map::ResourceKind::Wood)
                    && super::super::dropoff::ring_distance(b.footprint, tile) <= 64
            }) && self.steward_build_near(
                worker,
                BuildingKind::LumberCamp,
                tile,
                s,
                budget,
                work,
            ) {
                break;
            }
        }
    }
}
