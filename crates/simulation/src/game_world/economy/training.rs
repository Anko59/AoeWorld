use super::{
    EconomyError, ProductionKind, UnitKind, VILLAGE_RULES,
    placement::{distance_squared, perimeter, position},
};
use crate::GameWorld;
use aoe_core::{ChunkCoord, EntityId, PlayerId, SPATIAL_CHUNK_TILES};

pub(crate) mod army;
pub(crate) mod production;
pub(crate) mod rally;
pub(crate) mod timers;

impl GameWorld {
    pub fn issue_train(
        &mut self,
        player: PlayerId,
        center: EntityId,
        kind: UnitKind,
    ) -> Result<(), EconomyError> {
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let ordered = self
            .research_rules(player)
            .training_source(kind, researched);
        let kind = self
            .research_rules(player)
            .resolve_rank(ordered, researched);
        let origin = self.research_rules(player).fork_origin(ordered, researched);
        let building = self
            .economy
            .buildings
            .get(&center)
            .ok_or(EconomyError::UnknownEntity)?;
        if building.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !building.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        if kind.army_leader() && building.kind != crate::BuildingKind::Castle {
            return Err(EconomyError::WrongUnitKind);
        }
        let entry = crate::civilisation::Catalogue(self.civilisation_rules(player))
            .unit(kind)
            .ok_or(EconomyError::WrongUnitKind)?;
        let site = entry
            .site(building.kind)
            .ok_or(EconomyError::WrongUnitKind)?;
        if kind == UnitKind::Steward && self.steward_reserved(building, None) {
            return Err(EconomyError::StewardExists);
        }
        if kind == UnitKind::Governor {
            self.governor_trainable(player, building)?;
        }
        if kind.is_councillor() {
            self.councillor_trainable(player, kind)?;
        }
        self.require_age(player, entry.age)?;
        if !entry.unlocked(site, researched) {
            return Err(EconomyError::TechRequirementMissing);
        }
        if building.production_queue.len() >= VILLAGE_RULES.production_queue_limit {
            return Err(EconomyError::TrainingQueueFull);
        }
        if kind.needs_food_upkeep() && self.food_upkeep(player).1 {
            return Err(EconomyError::InsufficientFood);
        }
        let training = self
            .player_unit_training(player, kind)
            .ok_or(EconomyError::WrongUnitKind)?;
        let total_ticks = self.training_duration(
            player,
            building.kind,
            kind,
            researched,
            training.seconds,
            (entry.sites.len() > 1).then_some(site.seconds),
        );
        self.enqueue_production(
            center,
            player,
            ProductionKind::trained(origin, kind),
            total_ticks,
            training.cost,
        )?;
        if kind.is_naval() && self.base_unit_stats(player, kind).attack > 0 {
            self.economy.warship_purchases += 1;
        }
        Ok(())
    }

    fn training_duration(
        &self,
        player: PlayerId,
        building: super::BuildingKind,
        kind: UnitKind,
        researched: u128,
        base_seconds: u32,
        site_seconds: Option<u32>,
    ) -> u64 {
        let seconds = site_seconds.unwrap_or(base_seconds);
        let total_ticks = (u64::from(self.config.tick_hz) * u64::from(seconds)).max(1);
        let total_ticks = self
            .economy
            .team_bonuses
            .get(&player)
            .map_or(total_ticks, |team| {
                team.training_ticks(kind, building, total_ticks)
            });
        self.scale_personal_queue_time(player, building, Some(kind), researched, total_ticks)
    }

    pub(super) fn advance_training(&mut self, changed: &mut Vec<EntityId>) {
        let centers = self.begin_queues(true);
        #[cfg(test)]
        {
            self.economy.tick_work.training_buildings = centers.len();
            self.economy.tick_work.spawn_units = 0;
        }
        for id in centers {
            self.economy.queues.cursor = Some(id);
            self.mark_building_changed(id);
            let step = self.queue_step(id);
            let Some(building) = self.economy.buildings.get_mut(&id) else {
                continue;
            };
            // Housing blocks progress, while the prepaid queue remains intact.
            if self
                .economy
                .players
                .get(&building.player)
                .is_none_or(|state| state.population_used >= state.population_cap)
            {
                self.sleep_training(id, false);
                continue;
            }
            let Some(entry) = building.production_queue.front_mut() else {
                continue;
            };
            let Some(kind) = entry.kind.unit() else {
                continue;
            };
            let completed = entry.progress_ticks == entry.total_ticks;
            entry.progress_ticks = entry
                .progress_ticks
                .saturating_add(step)
                .min(entry.total_ticks);
            if entry.progress_ticks != entry.total_ticks {
                self.sleep_training(id, false);
                continue;
            }
            let ordered = entry.kind.origin().unwrap_or(kind);
            let entry = entry.id;
            let mut rally = building.rally_point;
            let footprint = building.footprint;
            let player = building.player;
            let castle = building.kind == crate::BuildingKind::Castle;
            let army = self.army_place(player, id, entry);
            // A person's new Steward goes into the Town Center that trained it.
            let stays = self.steward_stays_home(player, kind, id);
            // The isometric screen's bottom tip is max/max (screen y grows
            // with world x+y). A rally point takes priority over that exit.
            let front = footprint.max;
            let march =
                army.filter(|_| kind != UnitKind::Governor && !kind.is_councillor() && !stays);
            let goal = march.and_then(|place| self.army_ground(kind, place));
            if march.is_some() && goal.is_none() {
                self.retry_army_head(player, id, entry);
                continue;
            }
            // The same command that owns a recruit's walk chooses his exit.
            // A flag across a wall must not strand a paid reinforcement there.
            let captain = self.recruiting_captain_at(id, player);
            let destination = captain
                .filter(|_| self.vision.human_seats.contains(&player))
                .map(|(at, _)| at)
                .or_else(|| rally.map(|r| r.position.tile_floor()));
            let toward = goal.or(destination).unwrap_or(front);
            let exits = training_exits(footprint, toward);
            let mut connected = goal.is_none();
            #[cfg(test)]
            let mut inspected = 0;
            let mut environment_pending = false;
            // A seat never walks out: it is created inside the Palace, so no exit is needed.
            let seat_tile = kind.is_councillor().then_some(footprint.min);
            // Without an army to join, a building between two areas lets the
            // recruit out on the side he is wanted (#3170).
            let personal = goal.is_none() && self.vision.human_seats.contains(&player);
            let soldier = personal && self.soldier_role(player, kind).is_some();
            let footprint_target = match captain {
                Some((_, shelter)) if personal => shelter,
                None if soldier => rally.and_then(|r| match r.target {
                    rally::RallyTarget::Building(id) => self
                        .building(id)
                        .filter(|b| b.player == player)
                        .map(|b| b.footprint),
                    _ => None,
                }),
                _ => None,
            };
            let approaches = footprint_target.map(perimeter);
            let wait = personal && (captain.is_some() || (soldier && rally.is_some()));
            // The first attempt is immediate. A completed head, including one
            // restored from a save, retries on the building's tick each second.
            let hz = u64::from(self.config.tick_hz);
            let phase = (self.tick.0 % hz + hz - u64::from(id.0) % hz) % hz;
            if completed && (soldier || (personal && kind == UnitKind::Engineer)) && phase != 0 {
                self.retry_split_exit(id, hz - phase);
                continue;
            }
            let flag = destination.filter(|_| wait && approaches.is_none());
            let wanted = (goal.is_none() && flag.is_none() && approaches.is_none())
                .then(|| self.wanted_beyond_exits(player, kind, footprint, destination))
                .flatten();
            let covered = flag.filter(|&at| self.army_tile(kind, at, 0).is_none());
            let mut free_exits = Vec::new();
            let mut elsewhere = None;
            let spawn = seat_tile.or_else(|| {
                let found = exits.into_iter().find(|tile| {
                    let free = self
                        .unit_tile_passable(kind, *tile, &|| false)
                        .unwrap_or_else(|_| {
                            environment_pending = true;
                            false
                        })
                        && !self.economy.blocked_tiles.contains(tile)
                        && goal.is_none_or(|to| {
                            let joined = self.army_can_walk(player, kind, *tile, to);
                            connected |= joined;
                            joined
                        })
                        && !self
                            .chunks
                            .get(&ChunkCoord {
                                x: tile.x.div_euclid(SPATIAL_CHUNK_TILES),
                                y: tile.y.div_euclid(SPATIAL_CHUNK_TILES),
                            })
                            .into_iter()
                            .flatten()
                            .any(|id| {
                                #[cfg(test)]
                                {
                                    inspected += 1;
                                }
                                !self.embarked(*id)
                                    && self
                                        .unit(*id)
                                        .is_some_and(|u| u.position.tile_floor() == *tile)
                            });
                    if !free {
                        return false;
                    }
                    let leads = if covered.is_some() {
                        free_exits.push(*tile);
                        false
                    } else if let Some(at) = flag {
                        self.army_can_walk(player, kind, *tile, at)
                    } else if let Some(tiles) = &approaches {
                        tiles.iter().any(|&to| {
                            !self.economy.blocked_tiles.contains(&to)
                                && self
                                    .unit_tile_passable(kind, to, &|| false)
                                    .unwrap_or(false)
                                && self.army_can_walk(player, kind, *tile, to)
                        })
                    } else {
                        wanted.is_none_or(|to| self.army_can_walk(player, kind, *tile, to))
                    };
                    if !leads {
                        elsewhere.get_or_insert(*tile);
                    }
                    leads
                });
                if let Some(at) = covered
                    && !free_exits.is_empty()
                {
                    // Compare landings before exits. The first free exit
                    // might only reach the far side of a nearby wall.
                    let mut nearby: Vec<_> = (1..256)
                        .filter_map(|n| self.army_tile(kind, at, n))
                        .collect();
                    nearby.sort_by_key(|&to| distance_squared(at, to));
                    for to in nearby {
                        if let Some(&exit) = free_exits
                            .iter()
                            .find(|&&exit| self.army_can_walk(player, kind, exit, to))
                        {
                            if let Some(point) = &mut rally {
                                point.position = position(to).ok()?;
                                point.target = rally::RallyTarget::Ground(point.position);
                            }
                            return Some(exit);
                        }
                    }
                }
                if wait { found } else { found.or(elsewhere) }
            });
            #[cfg(test)]
            {
                self.economy.tick_work.spawn_units += inspected;
            }
            let Some(tile) = spawn else {
                if !connected && !environment_pending {
                    self.retry_army_head(player, id, entry);
                } else if elsewhere.is_some() && !environment_pending {
                    self.retry_split_exit(id, hz - phase);
                } else if !environment_pending {
                    self.sleep_training(id, true);
                }
                continue;
            };
            let Ok(position) = position(tile) else {
                continue;
            };
            let researched = self.player_economy(player).map_or(0, |p| p.researched);
            let kind = self
                .research_rules(player)
                .resolve_rank(ordered, researched);
            self.economy.generals.commissioning_successor = kind == UnitKind::Captain
                && self
                    .economy
                    .generals
                    .castles
                    .get(&id)
                    .and_then(|g| self.economy.generals.commands.get(g))
                    .is_some_and(|c| c.successor(self).is_some());
            let spawned = if seat_tile.is_some() {
                self.spawn_placed(player, kind, position)
            } else {
                self.spawn_kind(player, kind, position)
            };
            self.economy.generals.commissioning_successor = false;
            if let Ok(unit) = spawned {
                if let Some(origin) = self.research_rules(player).fork_origin(ordered, researched) {
                    let at = self.lookup[&unit];
                    self.units[at].state.upgrade_origin = Some(origin);
                }
                if kind == UnitKind::Captain {
                    self.bind_captain_castle(unit, id);
                }
                self.stop_production_head(id);
                if let Some(building) = self.economy.buildings.get_mut(&id) {
                    building.production_queue.pop_front();
                    self.release_queued_units(player, 1);
                }
                self.start_production_head(id);
                self.finish_captain_recruit(id, unit, captain.is_some());
                self.governor_places_trained(player, unit, kind, id);
                if kind.is_councillor() {
                    self.seat_councillor(unit, id);
                }
                let joined = (kind == UnitKind::Spy
                    && self.ranger_recruit(player, id, entry, unit))
                    || self.join_army(player, id, entry, unit)
                    || (kind == UnitKind::Captain
                        && castle
                        && (self.finish_general_recruit(player, id, entry, unit)
                            || self.send_replacement(unit, id)));
                if stays {
                    // Entering replaces the march to an army's flag and the rally.
                    // It trains villagers until its owner turns that off.
                    if let Some(home) = self.economy.steward_homes.get_mut(&unit) {
                        home.settings.training = true;
                        home.status.settings.training = true;
                    }
                    if !self.economy.garrison_orders.contains_key(&unit) {
                        let _ = self.send_steward_home(player, unit, id);
                    }
                    // A full Town Center lets its Steward in.
                    if self.economy.steward_waiting.contains(&unit) {
                        self.mark_sheltered(id);
                    }
                } else if kind.is_trader() {
                    self.begin_trade(unit, id);
                } else if joined {
                    // He walks to his army, wherever this building rallies.
                } else if let Some(rally) = rally {
                    self.apply_rally(unit, rally);
                }
                changed.push(unit);
                self.sleep_training(id, false);
            }
        }
        self.economy.queues.cursor = None;
        self.economy.queues.training.tick = self.tick.0;
    }
}

fn training_exits(
    footprint: aoe_core::TileRect,
    toward: aoe_core::TileCoord,
) -> Vec<aoe_core::TileCoord> {
    let front = footprint.max;
    let mut exits = perimeter(footprint);
    exits.sort_by_key(|tile| {
        (
            distance_squared(*tile, toward),
            distance_squared(*tile, front),
            tile.y,
            tile.x,
        )
    });
    exits
}
