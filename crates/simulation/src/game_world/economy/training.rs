use super::{
    EconomyError, ProductionKind, UnitKind, VILLAGE_RULES,
    placement::{distance_squared, perimeter, position},
};
use crate::{GameWorld, UnitCost};
use aoe_core::{ChunkCoord, EntityId, PlayerId, SPATIAL_CHUNK_TILES};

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
        let kind = kind.upgraded(researched);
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
        if !super::trainable_units(building.kind).contains(&kind) {
            return Err(EconomyError::WrongUnitKind);
        }
        if kind == UnitKind::Steward && self.steward_reserved(building, None) {
            return Err(EconomyError::StewardExists);
        }
        self.require_age(player, kind.required_age())?;
        if kind
            .required_tech()
            .is_some_and(|tech| !self.has_researched(player, tech))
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
        let (paid, seconds) = if kind == UnitKind::Villager {
            (
                UnitCost {
                    food: VILLAGE_RULES.villager_food_cost,
                    ..UnitCost::default()
                },
                VILLAGE_RULES.villager_training_seconds,
            )
        } else {
            let training = self
                .player_unit_training(player, kind)
                .ok_or(EconomyError::WrongUnitKind)?;
            (training.cost, training.seconds)
        };
        let percent = crate::training_speed_percent(building.kind, researched);
        let total_ticks =
            (u64::from(self.config.tick_hz) * u64::from(seconds) * 100 / percent).max(1);
        self.enqueue_production(
            center,
            player,
            ProductionKind::Unit(kind),
            total_ticks,
            paid,
        )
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
                .saturating_add(1)
                .min(entry.total_ticks);
            if entry.progress_ticks != entry.total_ticks {
                self.sleep_training(id, false);
                continue;
            }
            let rally = building.rally_point;
            let footprint = building.footprint;
            let player = building.player;
            // The isometric screen's bottom tip is max/max (screen y grows
            // with world x+y). A rally point takes priority over that exit.
            let front = footprint.max;
            let toward = rally.map_or(front, |rally| rally.position.tile_floor());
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
            let spawn = exits.into_iter().find(|tile| {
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
            let kind = kind.upgraded(self.player_economy(player).map_or(0, |p| p.researched));
            let spawned = self.spawn_kind(player, kind, position);
            if let Ok(unit) = spawned {
                if kind == UnitKind::General {
                    self.bind_general_castle(unit, id);
                }
                self.stop_production_head(id);
                if let Some(building) = self.economy.buildings.get_mut(&id) {
                    building.production_queue.pop_front();
                }
                self.start_production_head(id);
                self.finish_general_recruit(id, unit);
                if kind.is_trader() {
                    self.begin_trade(unit, id);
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
