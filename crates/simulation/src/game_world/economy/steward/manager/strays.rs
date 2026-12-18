//! Strays: an owned villager idle for a minute outside every Steward domain is taken in by its
//! owner's nearest active Steward it can walk to. The villager walks into that domain, where the
//! arrival is claimed and the Steward's job pass gives it work. A person's villager outside every
//! domain is never taken in: only a domain containing it may adopt it. Idle clocks are stamped
//! where a changed unit is already reported, so no pass scans every unit.
use super::*;

/// Game seconds a villager must stay idle outside every domain before it is taken in.
const STRAY_IDLE_SECONDS: u64 = 60;

impl GameWorld {
    /// Really idle: a villager with no order, no job and no garrison task.
    fn is_stray_idle(&self, unit: &crate::GameUnit) -> bool {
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
                towns.keys().any(|id| {
                    self.economy
                        .steward_homes
                        .get(id)
                        .is_some_and(|home| home.contains(at))
                })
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
            || self.inside_any_domain(at)
        {
            return false;
        }
        let Some((dest, to)) = self.nearest_steward_with_room(player, at) else {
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

    /// On a Steward's visit: takes in the owner's strays for which this Steward is the nearest
    /// active one by Town Center distance, while its domain has room.
    pub(super) fn steward_take_in_strays(
        &mut self,
        id: EntityId,
        player: PlayerId,
        budget: &mut Budget,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) {
        // A person's villager is only taken in by a Steward whose domain
        // already contains it (the ordinary job pass); a stray outside
        // every domain stays the person's own, never ordered across the
        // map by a Steward it does not belong to.
        if self.vision.human_seats.contains(&player) {
            return;
        }
        // A full domain takes no stray; room is re-checked after every adoption.
        if !self.steward_has_room(id) {
            return;
        }
        let due = STRAY_IDLE_SECONDS * u64::from(self.config.tick_hz);
        let now = self.tick.0;
        let clocks: Vec<EntityId> = self
            .economy
            .steward_idle_since
            .range((player, EntityId(0))..=(player, EntityId(u32::MAX)))
            .map(|(&(_, worker), _)| worker)
            .collect();
        for worker in clocks {
            let Some(unit) = self.unit(worker) else {
                self.economy.steward_idle_since.remove(&(player, worker));
                continue;
            };
            if !self.is_stray_idle(&unit) {
                self.economy.steward_idle_since.remove(&(player, worker));
                continue;
            }
            if unit.player != player
                || self.economy.stewards.controlled.contains_key(&worker)
                || self.economy.stewards.manual.contains(&worker)
                || self.economy.stewards.transfers.contains_key(&worker)
                || self.inside_any_domain(unit.position)
            {
                continue;
            }
            let Some(&(since, at)) = self.economy.steward_idle_since.get(&(player, worker)) else {
                continue;
            };
            if at != unit.position {
                // It moved since the clock started, so it was not idle all along.
                self.economy
                    .steward_idle_since
                    .insert((player, worker), (now, unit.position));
                continue;
            }
            if now < since + due {
                continue;
            }
            let Some((dest, to)) = self.nearest_steward_with_room(player, unit.position) else {
                continue;
            };
            if dest != id {
                continue;
            }
            budget.order(work);
            if !self.walk_to_steward_domain(worker, to) {
                continue;
            }
            self.economy.stewards.manual.insert(worker);
            self.economy.stewards.transfers.insert(worker, id);
            self.economy.steward_idle_since.remove(&(player, worker));
            self.route_metrics.steward_strays_adopted += 1;
            changed.push(worker);
            if !self.steward_has_room(id) {
                break;
            }
        }
    }

    /// Whether the Steward's domain can take one more villager, counting walkers on their way.
    fn steward_has_room(&self, id: EntityId) -> bool {
        self.economy.steward_homes.get(&id).is_some_and(|home| {
            home.workers.len() + self.economy.stewards.transfers.to(id).count() < home.cap()
        })
    }

    /// The owner's active Steward with room nearest to `at`, ties by identifier,
    /// among those the villager at `at` can actually walk to: the Euclidean
    /// nearest may sit across water or an unbroken wall, and ordering the
    /// walk anyway sends the villager toward a place it cannot reach.
    fn nearest_steward_with_room(
        &self,
        player: PlayerId,
        at: WorldPosition,
    ) -> Option<(EntityId, WorldPosition)> {
        let towns = self.economy.stewards.by_player.get(&player)?;
        let available = towns
            .iter()
            .filter_map(|(&id, &center)| self.steward_has_room(id).then_some((id, center)));
        self.nearest_walkable_steward(player, at, available)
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
