//! Strays: an owned villager idle for a minute outside every Steward domain is taken in by its
//! owner's nearest active Steward it can walk to. The villager walks into that domain, where the
//! arrival is claimed and the Steward's job pass gives it work. A person's villager outside every
//! domain is never taken in: only a domain containing it may adopt it. Idle clocks are stamped
//! where a changed unit is already reported, so no pass scans every unit.
use super::*;
use crate::STEWARD_RULES;
use aoe_core::{TileCoord, TileRect};
use aoe_map::RegionReachability;
use std::collections::HashMap;

/// Game seconds a villager must stay idle outside every domain before it is taken in.
const STRAY_IDLE_SECONDS: u64 = 60;

/// The domains that may reach each 64-tile cell of the map.
type DomainCells = HashMap<(i32, i32), Vec<EntityId>>;

/// The 64-tile cell of the map a tile lies in.
fn cell(tile: TileCoord) -> (i32, i32) {
    (tile.x.div_euclid(64), tile.y.div_euclid(64))
}

impl GameWorld {
    /// Really idle: a villager with no order, no job and no garrison task.
    pub(in crate::game_world) fn is_stray_idle(&self, unit: &crate::GameUnit) -> bool {
        unit.kind == UnitKind::Villager
            && unit.hp > 0
            && !unit.moving
            && !unit.planning
            && matches!(unit.task, crate::UnitTask::Idle | crate::UnitTask::Carrying)
            && self
                .lookup
                .get(&unit.id)
                .is_none_or(|&i| self.units[i].order.is_none())
            && !self.economy.gatherers.contains_key(&unit.id)
            && !self.economy.builders.contains_key(&unit.id)
            && !self.economy.garrison_orders.contains_key(&unit.id)
    }

    /// A job was recorded for `id`, so it is busy: its idle clock stops. Jobs are recorded
    /// without a changed-unit report, so this is one of the places that clears a clock.
    pub(crate) fn stop_stray_clock(&mut self, id: EntityId) {
        self.villager_took_job(id);
        if self.economy.steward_idle_since.is_empty() {
            return;
        }
        match self.unit(id).map(|u| u.player) {
            Some(player) => {
                self.economy.steward_idle_since.remove(&(player, id));
            }
            // Already gone: its owner is unknown, so drop the clock whoever held it.
            None => self
                .economy
                .steward_idle_since
                .retain(|&(_, worker), _| worker != id),
        }
    }

    /// Starts or keeps a villager's idle clock. A clock is only valid where the villager stood
    /// when it started: a villager that walked, and so had orders, starts a new clock.
    pub(crate) fn note_stray_idle(&mut self, unit: &crate::GameUnit) {
        if !self.is_stray_idle(unit) {
            self.economy
                .steward_idle_since
                .remove(&(unit.player, unit.id));
            return;
        }
        self.villager_fell_idle(unit);
        let now = self.tick.0;
        let clock = self
            .economy
            .steward_idle_since
            .entry((unit.player, unit.id))
            .or_insert((now, unit.position));
        if clock.1 != unit.position {
            *clock = (now, unit.position);
        }
    }

    /// Whether `at` lies inside any Steward domain, of any player. A vacant domain still
    /// counts: its villagers belong to a realm that merely has no Steward seated right now.
    #[cfg(test)]
    fn inside_any_domain(&self, at: WorldPosition) -> bool {
        self.economy
            .steward_homes
            .values()
            .any(|home| home.contains(at))
    }

    /// Whether a Steward already has this villager: it controls or is walking
    /// it, or the villager stands in a domain of its owner. Such a villager
    /// belongs to that office and is never another office's to take.
    pub(crate) fn steward_claims(
        &self,
        player: PlayerId,
        worker: EntityId,
        at: WorldPosition,
    ) -> bool {
        let offices = &self.economy.stewards;
        offices.controlled.contains_key(&worker)
            || offices.transfers.contains_key(&worker)
            || offices.by_player.get(&player).is_some_and(|towns| {
                let Some(cells) = &offices.town_cells else {
                    return towns.keys().any(|&id| self.domain_holds(id, at));
                };
                let near = cells.get(&cell(at.tile_floor()));
                let holds = near.is_some_and(|ids| {
                    ids.iter()
                        .any(|id| towns.contains_key(id) && self.domain_holds(*id, at))
                });
                #[cfg(test)]
                assert_eq!(holds, towns.keys().any(|&id| self.domain_holds(id, at)));
                holds
            })
    }

    /// A villager another office has released (a Vassal's builder whose job
    /// ended) walks to the nearest Steward domain of its owner it can reach,
    /// with room, as a stray taken in, but at once: no idle minute, and for
    /// any owner. A villager already in a domain is left to that Steward's
    /// job pass.
    pub(crate) fn steward_take_in_released(&mut self, worker: EntityId) -> bool {
        let Some(unit) = self.unit(worker) else {
            return false;
        };
        let (player, at) = (unit.player, unit.position);
        if unit.kind != UnitKind::Villager
            || self.economy.stewards.controlled.contains_key(&worker)
            || self.economy.stewards.manual.contains(&worker)
            || self.economy.stewards.transfers.contains_key(&worker)
            || self.in_a_mapped_domain(at)
        {
            return false;
        }
        let Some((dest, to)) = self.nearest_steward_with_room(player, at, &mut 0) else {
            return false;
        };
        if !self.walk_to_steward_domain(worker, to) {
            return false;
        }
        self.economy.stewards.manual.insert(worker);
        self.economy.stewards.transfers.insert(worker, dest);
        self.economy.steward_idle_since.remove(&(player, worker));
        self.route_metrics.steward_strays_adopted += 1;
        true
    }

    /// A Steward's builder that finished outside its domain walks back to it,
    /// or to the nearest Steward with room when it cannot. Its place was kept,
    /// so it is claimed again even above the limit. False when it was on no
    /// loan or stands in the domain, where the job pass finds it. While the
    /// way back is not known yet the loan stays and is looked at again.
    pub(crate) fn steward_takes_back(&mut self, worker: EntityId) -> bool {
        let Some(steward) = self.economy.dispatch.loaned.remove(&worker) else {
            return false;
        };
        let Some(unit) = self.unit(worker) else {
            return false;
        };
        let (player, at) = (unit.player, unit.position);
        let home = self.economy.steward_homes.get(&steward);
        if home.is_some_and(|home| home.owns(at)) {
            return false;
        }
        let towns = self.economy.stewards.by_player.get(&player);
        let own = towns.and_then(|towns| towns.get(&steward).map(|&center| (steward, center)));
        if own.is_some_and(|(_, center)| {
            let to = super::arrival_point(center, at);
            matches!(
                self.steward_walk_reachability(player, unit.kind, at, to),
                RegionReachability::Unknown
            )
        }) {
            self.economy.dispatch.loaned.insert(worker, steward);
            return false;
        }
        self.release_steward_worker(worker);
        if let Some((dest, to)) =
            self.nearest_walkable_steward(player, at, own.into_iter(), |_| true)
            && self.walk_to_steward_domain(worker, to)
        {
            self.economy.stewards.manual.insert(worker);
            self.economy.stewards.transfers.insert(worker, dest);
            self.economy.steward_idle_since.remove(&(player, worker));
            self.route_metrics.loaned_builders_returned += 1;
            return true;
        }
        self.steward_take_in_released(worker)
    }

    /// Whether `worker` stands outside the domain of the Steward it is on loan
    /// from, or the farm it built does: the Steward gives no work on that one,
    /// also when its builder stood just inside the edge.
    pub(crate) fn builds_abroad(&self, worker: EntityId, farm: Option<TileRect>) -> bool {
        self.economy
            .dispatch
            .loaned
            .get(&worker)
            .is_some_and(|steward| {
                let home = self.economy.steward_homes.get(steward);
                self.unit(worker).is_some_and(|unit| {
                    !home.is_some_and(|home| {
                        home.owns(unit.position) && farm.is_none_or(|farm| home.covers(farm, 0))
                    })
                })
            })
    }

    /// Looks again at the builders whose way back was not known when their
    /// work ended, and forgets those that have something else to do.
    pub(crate) fn loaned_builders_return(&mut self) {
        let waiting: Vec<_> = self.economy.dispatch.loaned.keys().copied().collect();
        for worker in waiting {
            if self.economy.builders.contains_key(&worker) {
                continue;
            }
            if self
                .unit(worker)
                .is_some_and(|unit| self.is_stray_idle(&unit))
            {
                self.steward_takes_back(worker);
            } else {
                self.economy.dispatch.loaned.remove(&worker);
            }
        }
    }

    /// Sends every due stray to its nearest Steward with room. Each realm
    /// looks once in `full_visit_ticks`, in its own turn: one look at its idle
    /// villagers, not one by each of its Stewards at the same ones.
    pub(super) fn steward_take_in_strays(
        &mut self,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) {
        let period = self.config.ticks(STEWARD_RULES.full_visit_ticks).max(1);
        // A person's villager is only taken in by a Steward whose domain
        // already contains it (the ordinary job pass); a stray outside
        // every domain stays the person's own, never ordered across the
        // map by a Steward it does not belong to.
        let looking: Vec<PlayerId> = self
            .economy
            .stewards
            .by_player
            .keys()
            .filter(|player| (self.tick.0 + u64::from(player.0)).is_multiple_of(period))
            .filter(|player| !self.vision.human_seats.contains(player))
            .copied()
            .collect();
        let mut domains = None;
        for player in looking {
            self.realm_takes_in_strays(player, &mut domains, work, changed);
        }
    }

    fn realm_takes_in_strays(
        &mut self,
        player: PlayerId,
        domains: &mut Option<DomainCells>,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) {
        let due = STRAY_IDLE_SECONDS * u64::from(self.config.tick_hz);
        let now = self.tick.0;
        let waiting: Vec<_> = self
            .economy
            .steward_idle_since
            .range((player, EntityId(0))..=(player, EntityId(u32::MAX)))
            .filter(|&(_, &(since, _))| now >= since + due)
            .map(|(&(_, worker), &(_, at))| (worker, at))
            .collect();
        let mut builds = 0;
        for (worker, at) in waiting {
            let stray = self.unit(worker).filter(|unit| self.is_stray_idle(unit));
            let Some(unit) = stray else {
                self.economy.steward_idle_since.remove(&(player, worker));
                continue;
            };
            if unit.player != player
                || self.economy.stewards.controlled.contains_key(&worker)
                || self.economy.stewards.manual.contains(&worker)
                || self.economy.stewards.transfers.contains_key(&worker)
                || domains
                    .get_or_insert_with(|| {
                        builds += 1;
                        self.domains_by_cell()
                    })
                    .get(&cell(unit.position.tile_floor()))
                    .is_some_and(|near| near.iter().any(|h| self.domain_holds(*h, unit.position)))
            {
                continue;
            }
            if at != unit.position {
                // It moved since the clock started, so it was not idle all along.
                self.economy
                    .steward_idle_since
                    .insert((player, worker), (now, unit.position));
                continue;
            }
            self.route_metrics.stray_searches += 1;
            let mut tried = 0;
            let span = self.steward_span("steward_stray_search");
            let found = self.nearest_steward_with_room(player, unit.position, &mut tried);
            drop(span);
            self.route_metrics.stray_tiles += tried;
            let Some((steward, to)) = found else {
                self.route_metrics.stray_misses += 1;
                continue;
            };
            if !work.order(Errand::Transfer, self.walk_to_steward_domain(worker, to)) {
                continue;
            }
            self.economy.stewards.manual.insert(worker);
            self.economy.stewards.transfers.insert(worker, steward);
            self.economy.steward_idle_since.remove(&(player, worker));
            self.route_metrics.steward_strays_adopted += 1;
            changed.push(worker);
        }
        self.route_metrics.town_maps += builds;
    }

    /// Every domain, of any player, by the cells of the map it may reach.
    fn domains_by_cell(&self) -> DomainCells {
        let reach = STEWARD_RULES.radius_tiles + 1;
        let mut domains = DomainCells::new();
        for (&id, home) in &self.economy.steward_homes {
            let c = home.center.tile_floor();
            let (first, last) = (
                cell(TileCoord::new(c.x - reach, c.y - reach)),
                cell(TileCoord::new(c.x + reach, c.y + reach)),
            );
            for y in first.1..=last.1 {
                for x in first.0..=last.0 {
                    domains.entry((x, y)).or_default().push(id);
                }
            }
        }
        domains
    }

    fn domain_holds(&self, id: EntityId, at: WorldPosition) -> bool {
        self.economy
            .steward_homes
            .get(&id)
            .is_some_and(|home| home.contains(at))
    }

    /// Whether the Steward's domain can take one more villager, counting walkers on their way.
    fn steward_has_room(&self, id: EntityId) -> bool {
        self.steward_can_receive(id, 0)
    }

    /// The owner's active Steward with room nearest to `at`, ties by identifier,
    /// among those the villager at `at` can actually walk to: the Euclidean
    /// nearest may sit across water or an unbroken wall, and ordering the
    /// walk anyway sends the villager toward a place it cannot reach.
    fn nearest_steward_with_room(
        &self,
        player: PlayerId,
        at: WorldPosition,
        tried: &mut u64,
    ) -> Option<(EntityId, WorldPosition)> {
        let towns = self.economy.stewards.by_player.get(&player)?;
        let towns = towns.iter().map(|(&id, &center)| (id, center));
        let room = |id| self.steward_has_room(id);
        self.nearest_walkable_steward_counted(player, at, towns, room, tried)
    }

    /// The idle clocks as saved records.
    pub(crate) fn idle_clock_records(&self) -> Vec<(PlayerId, EntityId, u64, WorldPosition)> {
        self.economy
            .steward_idle_since
            .iter()
            .map(|(&(player, id), &(since, at))| (player, id, since, at))
            .collect()
    }

    /// Restores the idle clocks from saved records.
    pub(crate) fn restore_idle_clocks(
        &mut self,
        records: &[(PlayerId, EntityId, u64, WorldPosition)],
    ) {
        self.economy.steward_idle_since = records
            .iter()
            .map(|&(player, id, since, at)| ((player, id), (since, at)))
            .collect();
    }

    /// Villagers taken in as strays, for diagnostics and tests.
    pub fn steward_strays_adopted(&self) -> u64 {
        self.route_metrics.steward_strays_adopted
    }
}
