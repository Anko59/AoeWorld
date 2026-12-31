//! A place in a domain belongs to whoever lives there, managed or not, a
//! villager in training, or one on its way. The roster alone misses those the
//! Steward has not been able to take on.
use super::*;
use crate::STEWARD_RULES;
use crate::game_world::IdMap;
use aoe_map::RegionReachability;

/// Fields that fit round a new Mill, camp or Town Center.
const DROP_OFF_PLACES: usize = 8;

impl GameWorld {
    /// Places taken in the domain now, each villager counted once. One that
    /// works for a neighbour counts there, wherever it stands. The live world
    /// is read: visits apply in order, and one may just have filled a place.
    pub(in crate::game_world) fn steward_places(&self, id: EntityId) -> usize {
        let Some(home) = self.economy.steward_homes.get(&id) else {
            return 0;
        };
        let offices = &self.economy.stewards;
        let villager = |worker: EntityId| {
            self.unit(worker)
                .is_some_and(|u| u.kind == UnitKind::Villager && u.hp > 0)
        };
        let here = home.members.iter().filter(|worker| {
            !offices.transfers.contains_key(worker)
                && offices.controlled.get(worker).is_none_or(|c| c.0 == id)
                && villager(**worker)
        });
        let away = home.workers.iter().filter(|worker| {
            !home.members.contains(worker)
                && !offices.transfers.contains_key(worker)
                && villager(**worker)
        });
        let sites = home.building_scan.known.iter();
        // Towers and Castles are not among the sites a pass reads, but
        // whoever shelters there comes back out to this domain.
        let occupied = &self.economy.occupied_garrisons;
        let local = |site: &EntityId| {
            !home.building_scan.known.contains(site)
                && self
                    .economy
                    .buildings
                    .get(site)
                    .is_some_and(|b| b.player == home.player && home.covers(b.footprint, 0))
        };
        // A covered building has its corner within the radius of the centre,
        // so only those cells are read. Its owner is read from the building.
        let center = home.center.tile_floor();
        let reach = STEWARD_RULES.radius_tiles + 1;
        let near = self.economy.stewards.shelters.near(center, reach);
        #[cfg(test)]
        let near = near.inspect(|_| {
            let looked = &self.economy.stewards.shelters.looked;
            looked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        let shelters = near.filter(|site| occupied.contains(site) && local(site));
        // Left out of release test runs, which time the count.
        #[cfg(all(test, debug_assertions))]
        {
            let uncounted = self.economy.stewards.shelters.near(center, reach);
            let mut found: Vec<_> = uncounted
                .filter(|site| occupied.contains(site) && local(site))
                .collect();
            found.sort_unstable();
            let all: Vec<_> = occupied.iter().copied().filter(local).collect();
            assert_eq!(found, all, "occupied shelters diverged from the cell index");
        }
        let inside = sites
            .copied()
            .chain(shelters)
            .filter_map(|site| self.economy.buildings.get(&site));
        here.count()
            + away.count()
            + offices.transfers.to(id).count()
            + inside
                .map(|b| {
                    let queued = b.queued_units().filter(|&k| k == UnitKind::Villager);
                    let sheltered = b.garrison.iter().map(|g| g.unit);
                    queued.count()
                        + sheltered
                            .filter(|u| u.kind == UnitKind::Villager && u.hp > 0)
                            .count()
                })
                .sum::<usize>()
    }

    /// How many villagers these Stewards have between them beyond their limits,
    /// once every free place of theirs is filled. An AI realm's has no limit.
    pub(in crate::game_world) fn steward_surplus(
        &self,
        stewards: impl Iterator<Item = EntityId>,
    ) -> usize {
        let homes = stewards.filter_map(|id| self.economy.steward_homes.get(&id));
        let (taken, places) = homes
            .filter(|home| !home.realm_office)
            .map(|home| (self.steward_places(home.id), home.cap()))
            .fold((0, 0), |sum, home| (sum.0 + home.0, sum.1 + home.1));
        taken.saturating_sub(places)
    }

    /// Whether one more villager may set out for this domain. `reserved` holds
    /// the departures of the running pass.
    pub(super) fn steward_can_receive(&self, id: EntityId, reserved: usize) -> bool {
        self.economy.steward_homes.get(&id).is_some_and(|home| {
            home.workers.len() + reserved < home.cap()
                && (home.realm_office || self.steward_places(id) < home.cap())
        })
    }

    /// Whether a Steward has this villager, or one with a free place on its
    /// roster will find the villager in its domain and take it on.
    pub(in crate::game_world) fn steward_employs(
        &self,
        player: PlayerId,
        worker: EntityId,
    ) -> bool {
        let offices = &self.economy.stewards;
        if offices.controlled.contains_key(&worker) || offices.transfers.contains_key(&worker) {
            return true;
        }
        let Some(at) = self.unit(worker).map(|u| u.position) else {
            return false;
        };
        offices.by_player.get(&player).is_some_and(|towns| {
            towns
                .keys()
                .filter_map(|id| self.economy.steward_homes.get(id))
                .any(|home| home.contains(at) && home.workers.len() < home.cap())
        })
    }

    /// Whether a Steward of `player` keeps `target` for a villager it lent out.
    pub(in crate::game_world) fn steward_holds_job_at(
        &self,
        player: PlayerId,
        target: crate::game_world::economy::gathering::WorkTarget,
    ) -> bool {
        let towns = self.economy.stewards.by_player.get(&player);
        towns.is_some_and(|towns| {
            towns
                .keys()
                .filter_map(|id| self.economy.steward_homes.get(id))
                .any(|home| home.held_jobs.values().any(|job| job.target == target))
        })
    }

    /// Idle residents a full roster can never take on: they stand in the
    /// domain without a manager until a place opens elsewhere. One its owner
    /// stopped or sent there stays.
    fn steward_unplaced<'a>(
        &'a self,
        home: &'a super::super::Home,
    ) -> impl Iterator<Item = EntityId> + 'a {
        let offices = &self.economy.stewards;
        // An AI realm's office has no limit, so nobody there lacks a place.
        let looked_at = if home.workers.len() >= home.cap() {
            home.members.len()
        } else {
            0
        };
        let residents = home.members.iter().copied().take(looked_at);
        residents.filter(move |id| {
            !offices.controlled.contains_key(id)
                && !offices.manual.contains(id)
                && !self.villager_posted(*id)
                && !offices.transfers.contains_key(id)
                && self.unit(*id).is_some_and(|u| {
                    self.is_stray_idle(&u)
                        && !self.office_danger_at(u.player, u.position.tile_floor())
                })
        })
    }

    /// Sends the villagers without a place to the nearest neighbouring domain
    /// that has one and that they can walk to: next door or, under a Governor,
    /// anywhere in its province, never across the map. Returns those who stay.
    pub(super) fn steward_place_next_door(
        &mut self,
        from: EntityId,
        player: PlayerId,
        work: &mut StewardWork,
        incoming: &mut IdMap<usize>,
        changed: &mut Vec<EntityId>,
    ) -> Vec<EntityId> {
        let mut waiting: Vec<_> = self
            .steward_unplaced(&self.economy.steward_homes[&from])
            .collect();
        waiting.retain(|&worker| {
            let Some((dest, center)) = self.steward_place_for(player, from, worker, incoming)
            else {
                return true;
            };
            let sent = self.steward_start_transfer(worker, dest, center, incoming, changed);
            work.order(Errand::Transfer, sent);
            if sent {
                // Moved once: it is not passed on again until it has worked.
                self.economy.stewards.relocated.insert(worker);
            }
            !sent
        });
        waiting
    }

    fn steward_place_for(
        &self,
        player: PlayerId,
        from: EntityId,
        worker: EntityId,
        incoming: &IdMap<usize>,
    ) -> Option<(EntityId, WorldPosition)> {
        let at = self.unit(worker)?.position;
        let towns = self.economy.stewards.by_player.get(&player)?;
        let near = towns
            .iter()
            .map(|(&id, &center)| (id, center))
            .filter(|&(id, _)| id != from && self.steward_neighbours(from, id));
        // Whether a town lacks work walks its people: asked nearest first,
        // and only of those with room, not of every neighbour for each villager.
        self.nearest_walkable_steward(player, at, near, |id| {
            self.steward_can_receive(id, incoming.get(&id).copied().unwrap_or(0))
                && !self.steward_lacks_work(id)
        })
    }

    /// Whether a domain cannot employ the villagers it has: somebody there finds
    /// nothing to do, or it is sending its own away. A free place there is no
    /// work, and whoever came would only be sent on. One without room for
    /// another Farm can still have wood or gold to gather, and trains for it.
    pub(super) fn steward_lacks_work(&self, id: EntityId) -> bool {
        let offices = &self.economy.stewards;
        self.economy.steward_homes.get(&id).is_none_or(|home| {
            self.steward_looks_in_vain(home, 1)
                || home.members.iter().any(|worker| {
                    offices.relocated.contains(worker) && offices.transfers.contains_key(worker)
                })
        })
    }

    /// Whether two domains pass villagers on to each other: their radii meet,
    /// or one Governor rules the province both seats stand in.
    pub(in crate::game_world) fn steward_neighbours(&self, a: EntityId, b: EntityId) -> bool {
        let homes = &self.economy.steward_homes;
        let governed = |id: &EntityId| {
            let home = homes.get(id)?;
            let province = self.economy.provinces.at(home.center.tile_floor())?;
            self.province_governor(home.player, province)?;
            Some((home.player, province))
        };
        if governed(&a).is_some_and(|province| governed(&b) == Some(province)) {
            return true;
        }
        let reach = i64::from(2 * STEWARD_RULES.radius_tiles * aoe_core::FIXED_SUBUNITS_PER_TILE);
        homes
            .get(&a)
            .zip(homes.get(&b))
            .is_some_and(|(a, b)| dist2(a.center, b.center) <= reach * reach)
    }

    /// Whether somebody standing idle in the domain has looked for work that
    /// many times and found none. The list keeps those who have left since,
    /// and one walled in says nothing about the work outside.
    pub(super) fn steward_looks_in_vain(&self, home: &super::super::Home, tries: u8) -> bool {
        self.steward_jobless(home, tries).next().is_some()
    }

    /// Whether no road leads this villager to its Steward's Town Center: neither
    /// the near corner nor the far one can be reached.
    pub(super) fn steward_closed_in(&self, id: EntityId, worker: EntityId) -> bool {
        let home = &self.economy.steward_homes[&id];
        self.unit(worker).is_some_and(|u| {
            let near = arrival_point(home.center, u.position);
            let far = WorldPosition::new(2 * home.center.x - near.x, 2 * home.center.y - near.y);
            [near, far].into_iter().all(|to| {
                self.steward_walk_reachability(u.player, u.kind, u.position, to)
                    == RegionReachability::Unreachable
            })
        })
    }

    fn steward_jobless<'a>(
        &'a self,
        home: &'a super::super::Home,
        tries: u8,
    ) -> impl Iterator<Item = EntityId> + 'a {
        let looking = home.unemployed.iter().filter(move |(worker, u)| {
            u.tries >= tries
                && home.members.contains(worker)
                && self.unit(**worker).is_some_and(|u| {
                    let town = std::iter::once((home.id, home.center));
                    self.is_stray_idle(&u)
                        && self
                            .nearest_walkable_steward(home.player, u.position, town, |_| true)
                            .is_some()
                })
        });
        looking.map(|(&worker, _)| worker)
    }

    /// Places the sites being built here will open: one a Farm, a ring of
    /// fields a drop-off. A site nobody builds promises nothing.
    fn steward_places_rising(&self, home: &super::super::Home) -> usize {
        let sites = home.building_scan.known.iter();
        sites
            .filter(|&&site| self.economy.builders.assigned_count(site) > 0)
            .filter_map(|site| self.economy.buildings.get(site))
            .filter(|b| !b.is_complete())
            .map(|b| match b.kind {
                BuildingKind::Farm => 1,
                BuildingKind::Mill
                | BuildingKind::LumberCamp
                | BuildingKind::MiningCamp
                | BuildingKind::TownCenter => DROP_OFF_PLACES,
                _ => 0,
            })
            .sum()
    }

    /// How many villagers a Town Center here keeps in its queue: the usual
    /// number while everyone has work or waits for a site being built, one
    /// at a time while a single one, or no more than a tenth, looked twice in
    /// vain, none beyond.
    pub(super) fn steward_training_pace(&self, home: &super::super::Home) -> usize {
        // An AI realm sets its own numbers.
        if home.realm_office {
            return TOWN_CENTER_QUEUE;
        }
        let jobless = self.steward_jobless(home, 2).count();
        if jobless == 0 {
            return TOWN_CENTER_QUEUE;
        }
        match jobless.saturating_sub(self.steward_places_rising(home)) {
            0 => TOWN_CENTER_QUEUE,
            // A young town is not stopped by one villager.
            left if left == 1 || left * 10 <= home.workers.len() => 1,
            _ => 0,
        }
    }

    /// Whether one more villager trained for this domain would have a place and
    /// work: hardly anybody here looks for work in vain, and no villager
    /// without a place could walk here instead. An AI realm sets its own
    /// numbers.
    pub(in crate::game_world) fn steward_may_train(&self, player: PlayerId, id: EntityId) -> bool {
        self.economy.steward_homes.get(&id).is_some_and(|home| {
            home.realm_office
                || (self.steward_training_pace(home) > 0
                    && self.steward_places(id) < home.cap()
                    && !self.steward_place_wanted(player, id))
        })
    }

    /// Whether those the full domains next door have beyond their limits would
    /// fill every free place around here. Most still work at a job of their
    /// own, and need a place the day it ends. Those who cannot walk here do
    /// not count.
    fn steward_places_spoken_for(
        &self,
        player: PlayerId,
        here: (EntityId, WorldPosition),
        near: &[&super::super::Home],
    ) -> bool {
        let count = |home: &super::super::Home| (self.steward_places(home.id), home.cap());
        let Some(own) = self.economy.steward_homes.get(&here.0) else {
            return false;
        };
        let (mut taken, mut places) = count(own);
        if taken >= places {
            return false;
        }
        for home in near.iter().filter(|home| !home.realm_office) {
            let (people, cap) = count(home);
            let mut beyond = home
                .members
                .iter()
                .filter(|id| !home.workers.contains(id))
                .filter_map(|&id| self.unit(id))
                .filter(|u| u.kind == UnitKind::Villager && u.hp > 0);
            if people > cap
                && !beyond.next().is_some_and(|u| {
                    let town = std::iter::once(here);
                    self.nearest_walkable_steward(player, u.position, town, |_| true)
                        .is_some()
                })
            {
                continue;
            }
            taken += people;
            places += cap;
        }
        taken >= places
    }

    /// Whether an unplaced villager of a neighbouring domain can walk here. Its own
    /// Steward sends it on its next visit; training now would take its place.
    pub(in crate::game_world) fn steward_place_wanted(
        &self,
        player: PlayerId,
        here: EntityId,
    ) -> bool {
        let Some(towns) = self.economy.stewards.by_player.get(&player) else {
            return false;
        };
        let Some(&center) = towns.get(&here) else {
            return false;
        };
        if self.steward_lacks_work(here) {
            return false;
        }
        let near: Vec<_> = towns
            .keys()
            .filter(|&&id| {
                id != here && self.active_steward(id) && self.steward_neighbours(id, here)
            })
            .filter_map(|id| self.economy.steward_homes.get(id))
            .collect();
        if self.steward_places_spoken_for(player, (here, center), &near) {
            return true;
        }
        near.iter()
            .flat_map(|home| self.steward_unplaced(home))
            .filter_map(|worker| self.unit(worker))
            .any(|u| {
                let town = std::iter::once((here, center));
                self.nearest_walkable_steward(player, u.position, town, |_| true)
                    .is_some()
            })
    }
}
