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
        let kind = self.upgrade_unit_kind(player, kind, researched);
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
        let profile = self.civilisation_rules(player);
        let imported = profile.and_then(|profile| profile.imported_unit(kind));
        let site = if kind.is_imported() {
            Some(
                imported
                    .and_then(|unit| {
                        unit.training_sites
                            .iter()
                            .find(|site| site.building == building.kind)
                    })
                    .ok_or(EconomyError::WrongUnitKind)?,
            )
        } else {
            if !super::trainable_units(building.kind).contains(&kind)
                || profile.is_some_and(|rules| !rules.unit_available(kind))
            {
                return Err(EconomyError::WrongUnitKind);
            }
            None
        };
        if kind == UnitKind::Steward && self.steward_reserved(building, None) {
            return Err(EconomyError::StewardExists);
        }
        if kind == UnitKind::Governor {
            self.governor_trainable(player, building)?;
        }
        if kind.is_councillor() {
            self.councillor_trainable(player, kind)?;
        }
        self.require_age(
            player,
            imported.map_or_else(|| kind.required_age(), |unit| unit.age),
        )?;
        let requires = imported.map_or_else(|| kind.required_tech(), |unit| unit.required);
        if imported
            .and_then(|unit| unit.counted_prerequisites)
            .is_some_and(|req| !req.met(researched))
            || [requires, site.and_then(|site| site.required)]
                .into_iter()
                .flatten()
                .any(|tech| researched & tech.bit() == 0)
        {
            return Err(EconomyError::TechRequirementMissing);
        }
        if kind == UnitKind::WarGalley && !self.has_researched(player, crate::Tech::WarGalley) {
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
        let seconds = site.map_or(training.seconds, |site| site.seconds);
        let percent = crate::training_speed_percent(building.kind, researched);
        let total_ticks =
            (u64::from(self.config.tick_hz) * u64::from(seconds) * 100 / percent).max(1);
        let total_ticks = self
            .economy
            .team_bonuses
            .get(&player)
            .map_or(total_ticks, |team| {
                team.training_ticks(kind, building.kind, total_ticks)
            });
        let total_ticks = self.scale_personal_queue_time(
            player,
            building.kind,
            Some(kind),
            researched,
            total_ticks,
        );
        self.enqueue_production(
            center,
            player,
            ProductionKind::Unit(kind),
            total_ticks,
            training.cost,
        )?;
        if kind.is_naval() && self.base_unit_stats(player, kind).attack > 0 {
            self.economy.warship_purchases += 1;
        }
        Ok(())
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
            let ProductionKind::Unit(kind) = entry.kind else {
                continue;
            };
            entry.progress_ticks = entry
                .progress_ticks
                .saturating_add(step)
                .min(entry.total_ticks);
            if entry.progress_ticks != entry.total_ticks {
                self.sleep_training(id, false);
                continue;
            }
            let entry = entry.id;
            let rally = building.rally_point;
            let footprint = building.footprint;
            let player = building.player;
            let army = self.army_place(player, id, entry);
            // The isometric screen's bottom tip is max/max (screen y grows
            // with world x+y). A rally point takes priority over that exit.
            let front = footprint.max;
            let toward = army
                .or(rally.map(|rally| rally.position))
                .map_or(front, |at| at.tile_floor());
            let mut exits = perimeter(footprint);
            exits.sort_by_key(|tile| {
                (
                    distance_squared(*tile, toward),
                    distance_squared(*tile, front),
                    tile.y,
                    tile.x,
                )
            });
            #[cfg(test)]
            let mut inspected = 0;
            let mut environment_pending = false;
            // A seat never walks out: it is created inside the Palace, so no exit is needed.
            let seat_tile = kind.is_councillor().then_some(footprint.min);
            let spawn = seat_tile.or_else(|| {
                exits.into_iter().find(|tile| {
                    self.unit_tile_passable(kind, *tile, &|| false)
                        .unwrap_or_else(|_| {
                            environment_pending = true;
                            false
                        })
                        && !self.economy.blocked_tiles.contains(tile)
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
                            })
                })
            });
            #[cfg(test)]
            {
                self.economy.tick_work.spawn_units += inspected;
            }
            let Some(tile) = spawn else {
                if !environment_pending {
                    self.sleep_training(id, true);
                }
                continue;
            };
            let Ok(position) = position(tile) else {
                continue;
            };
            let researched = self.player_economy(player).map_or(0, |p| p.researched);
            let kind = self.upgrade_unit_kind(player, kind, researched);
            let spawned = if seat_tile.is_some() {
                self.spawn_placed(player, kind, position)
            } else {
                self.spawn_kind(player, kind, position)
            };
            if let Ok(unit) = spawned {
                if kind == UnitKind::General {
                    self.bind_general_castle(unit, id);
                }
                self.stop_production_head(id);
                if let Some(building) = self.economy.buildings.get_mut(&id) {
                    building.production_queue.pop_front();
                    self.release_queued_units(player, 1);
                }
                self.start_production_head(id);
                self.finish_general_recruit(id, unit);
                self.governor_places_trained(player, unit, kind, id);
                if kind.is_councillor() {
                    self.seat_councillor(unit, id);
                }
                let joined = self.join_army(player, id, entry, unit);
                if kind.is_trader() {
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
