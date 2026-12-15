mod bulk;
mod idle;
mod market;
mod openings;
mod strays;
mod transfer;
mod transfers;

pub(crate) use transfers::Transfers;

use super::{StewardStatus, StewardWait, StewardWork, rules::Budget, snapshot::Snapshot};
use crate::{BuildingKind, GameWorld, UnitKind, VILLAGE_RULES};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, WorldPosition};
use std::collections::{BTreeMap, BTreeSet};

/// Villagers a Steward keeps queued at each Town Center it trains at.
const TOWN_CENTER_QUEUE: usize = 2;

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
        self.advance_office_transfers(changed);
        drop(span);
        let mut work = StewardWork::default();
        let due = self
            .economy
            .offices
            .due(crate::OfficeRank::Prefect, self.tick.0);
        let seated: Vec<_> = due
            .into_iter()
            .filter_map(|id| Some((id, self.office(id)?.holder?)))
            .filter(|&(office, holder)| {
                self.steward_transfer_settled(holder) || self.steward_visit_wanted(office, holder)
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
        let world = &*self;
        let finished: Vec<_> = world
            .economy
            .stewards
            .transfers
            .destinations()
            .filter(|&dest| !world.active_steward(dest) || visited.contains(&dest))
            .flat_map(|dest| {
                let inactive = !world.active_steward(dest);
                world
                    .economy
                    .stewards
                    .transfers
                    .to(dest)
                    .filter(move |&worker| inactive || world.steward_transfer_over(worker, dest))
            })
            .collect();
        for worker in finished {
            self.economy.stewards.transfers.remove(&worker);
        }
        self.steward_arrivals(&visited, changed);
        let mut incoming = self.economy.stewards.transfers.incoming();
        drop(span);
        let span = self.steward_span("steward_regions");
        self.steward_prepare_regions(&ids);
        drop(span);
        let mut preparing = Vec::new();
        let visit_by = self.tick.0 + self.config.ticks(crate::STEWARD_RULES.full_visit_ticks);
        for (office, id) in seated {
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                home.visit_by = visit_by;
                if home.walking.is_none()
                    && !self.vision.human_seats.is_empty()
                    && !self.vision.human_seats.contains(&home.player)
                {
                    self.route_metrics.radial_visits += 1;
                }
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
                if home.settings != settings {
                    home.council_at = 0;
                }
                home.settings = settings;
            }
            // A new worker sometimes needs just one of the town's
            // standing offers. A missed hire gets a full visit now.
            if self.town_hires(id, &mut work, changed) {
                continue;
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
            self.steward_send_away(
                id,
                &excess,
                &mut budget,
                &mut work,
                &mut incoming,
                changed,
                None,
            );
            drop(span);
            let span = self.steward_span("steward_adopt");
            self.steward_adopt(&snapshot);
            self.steward_take_in_strays(id, snapshot.player, &mut budget, &mut work, changed);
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
            let mut unemployed =
                self.steward_idle(id, &mut snapshot, &mut budget, &mut work, changed);
            let surveyed = self.steward_woodlot(
                &mut unemployed,
                &mut snapshot,
                &mut budget,
                &mut work,
                changed,
            );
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
            for _ in 0..if discover && !surveyed {
                unemployed.len()
            } else {
                0
            } {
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
            let vacancies = leaving
                .first()
                .and_then(|&worker| self.steward_vacancies(id, worker));
            let sent = self.steward_send_away(
                id,
                &leaving,
                &mut budget,
                &mut work,
                &mut incoming,
                changed,
                vacancies.as_ref(),
            );
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                for worker in &sent {
                    home.unemployed.remove(worker);
                }
            }
            self.economy.stewards.relocated.extend(sent);
            self.adjourn_town(id, true);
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
        let world = &*self;
        let arrived: Vec<_> = visited
            .iter()
            .flat_map(|&dest| {
                world
                    .economy
                    .stewards
                    .transfers
                    .to(dest)
                    .filter(move |&worker| {
                        world.unit(worker).is_some_and(|u| {
                            !u.moving
                                && !u.planning
                                && world.economy.steward_homes[&dest].owns(u.position)
                        })
                    })
                    .map(move |worker| (worker, dest))
            })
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
            // Keep the Town Center busy: a villager in training and the next
            // one waiting, as far as food, housing and the cap allow.
            for _ in b.production_queue.len()..TOWN_CENTER_QUEUE {
                if s.villagers + s.queued >= s.home.cap() {
                    break;
                }
                let Some(p) = self.player_economy(s.player) else {
                    return wait;
                };
                if p.stockpile.food < VILLAGE_RULES.villager_food_cost {
                    return StewardWait::Food;
                }
                if p.population_used as usize + s.global_queued >= p.population_cap as usize {
                    self.route_metrics.population_stalls += 1;
                    return StewardWait::Population;
                }
                if !budget.support_available() {
                    return wait;
                }
                budget.order(work);
                if self
                    .issue_train(s.player, b.id, UnitKind::Villager)
                    .is_err()
                {
                    break;
                }
                s.queued += 1;
                s.global_queued += 1;
            }
        }
        if s.villagers + s.queued >= s.home.cap() {
            return StewardWait::Full;
        }
        wait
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
                    && super::super::dropoff::ring_distance(b.footprint, tile)
                        <= super::construction::CAMP_DISTANCE_SQUARED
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
