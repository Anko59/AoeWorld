use super::*;

const BELL_RANGE: i32 = 25;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Work {
    Gather(u64),
    Farm(EntityId),
    Hunt(EntityId),
    Build(EntityId),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ShelterIntent {
    pub(crate) work: Option<Work>,
    pub(crate) bell: Option<EntityId>,
    /// Pulled back by an office from a fight (`office.rs`); it lets go when the danger is past.
    pub(crate) office: bool,
    /// It was a builder a Vassal's works hired: hired again when it goes back.
    pub(crate) hired: bool,
}

impl ShelterIntent {
    /// The office's to let out once calm: marked, and no bell holds it. A bell
    /// keeps the mark, so the all-clear returns a repairer to its repair.
    pub(super) fn called_out(&self) -> bool {
        self.office && self.bell.is_none()
    }
}

fn center(rect: TileRect) -> aoe_core::TileCoord {
    aoe_core::TileCoord::new(
        rect.min.x + rect.width() / 2,
        rect.min.y + rect.height() / 2,
    )
}

impl GameWorld {
    pub(super) fn shelter_intent(&self, kind: UnitKind, unit: EntityId) -> ShelterIntent {
        if kind != UnitKind::Villager {
            return ShelterIntent::default();
        }
        let work = self
            .hunting_target(unit)
            .map(Work::Hunt)
            .or_else(|| {
                self.economy.gatherers.get(&unit).map(|task| {
                    if let Some(animal) = task.animal {
                        Work::Hunt(animal)
                    } else if let Some(farm) = task.farm {
                        Work::Farm(farm)
                    } else {
                        Work::Gather(task.node)
                    }
                })
            })
            .or_else(|| {
                self.economy
                    .builders
                    .get(&unit)
                    .map(|task| Work::Build(task.building))
            });
        ShelterIntent {
            work,
            bell: None,
            office: false,
            hired: false,
        }
    }

    /// The farms whose farmers shelter or are on the way there: they go back
    /// to them afterwards.
    pub(in crate::game_world::economy) fn sheltered_farms(
        &self,
        player: PlayerId,
    ) -> std::collections::BTreeSet<EntityId> {
        let inside = self
            .player_building_ids(player)
            .into_iter()
            .filter_map(|id| self.economy.buildings.get(&id))
            .flat_map(|b| b.garrison.iter().map(|occupant| occupant.intent));
        inside
            .chain(self.economy.shelter_intents.values().copied())
            .chain(self.economy.safety.sorties.values().copied())
            .filter_map(|intent| match intent.work {
                Some(Work::Farm(farm)) => Some(farm),
                _ => None,
            })
            .collect()
    }

    /// Whether somebody else works the farm this villager left.
    pub(super) fn sheltered_farm_taken(&self, unit: EntityId, intent: ShelterIntent) -> bool {
        matches!(intent.work, Some(Work::Farm(farm)) if self
            .economy
            .gatherers
            .occupied(super::super::gathering::WorkTarget::Farm(farm), unit)
            > 0)
    }

    pub(super) fn resume_sheltered_work(
        &mut self,
        player: PlayerId,
        unit: EntityId,
        intent: ShelterIntent,
    ) {
        // The Steward finds the next job for whoever it has or can take on.
        let employed = self.steward_employs(player, unit);
        match intent.work {
            Some(Work::Gather(node)) => {
                let refused = self.issue_gather(player, unit, node).is_err();
                if refused && !employed {
                    self.gather_on_from_spent(unit, node);
                }
            }
            Some(Work::Farm(farm)) => {
                if self.sheltered_farm_taken(unit, intent) {
                    self.farm_beside_taken(unit, player, farm);
                } else {
                    let _ = self.issue_farm(player, unit, farm);
                }
            }
            Some(Work::Hunt(animal)) => {
                let _ = self.issue_hunt(player, &[unit], animal);
            }
            Some(Work::Build(building)) => {
                let closed = matches!(
                    self.issue_construct(player, &[unit], building),
                    Err(EconomyError::AlreadyComplete | EconomyError::UnknownEntity)
                );
                if closed && !employed {
                    self.build_on_from_closed(player, unit, building);
                }
                // An office's repairer keeps to the managers' reserve.
                if intent.office
                    && self.building(building).is_some_and(|b| b.is_complete())
                    && let Some(task) = self.economy.builders.get_mut(&unit)
                {
                    task.works_repair = true;
                }
                // Back on the works' job, the builder is the works' again.
                if intent.hired && self.economy.builders.contains_key(&unit) {
                    self.economy.dispatch.hired.insert(unit);
                }
            }
            None => {}
        }
    }

    pub fn issue_back_to_work(
        &mut self,
        player: PlayerId,
        building: EntityId,
    ) -> Result<(), EconomyError> {
        let shelter = self.building(building).ok_or(EconomyError::UnknownEntity)?;
        if shelter.player != player {
            return Err(EconomyError::NotOwner);
        }
        if self.building_garrison_capacity(&shelter) == 0 {
            return Err(EconomyError::WrongUnitKind);
        }
        self.release_matching(
            building,
            |occupant| occupant.unit.kind == UnitKind::Villager,
            true,
        );
        Ok(())
    }

    pub fn issue_town_bell(
        &mut self,
        player: PlayerId,
        building: EntityId,
    ) -> Result<(), EconomyError> {
        let shelter = self.building(building).ok_or(EconomyError::UnknownEntity)?;
        if shelter.player != player {
            return Err(EconomyError::NotOwner);
        }
        if shelter.kind != BuildingKind::TownCenter {
            return Err(EconomyError::WrongUnitKind);
        }
        if !shelter.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        let origin = center(shelter.footprint);
        let range = u64::from(BELL_RANGE.unsigned_abs()).pow(2);
        let shelters: Vec<_> = [
            BuildingKind::TownCenter,
            BuildingKind::Castle,
            BuildingKind::WatchTower,
            BuildingKind::GuardTower,
            BuildingKind::Keep,
        ]
        .into_iter()
        .flat_map(|kind| self.player_buildings_of(player, kind))
        .filter(|b| {
            b.is_complete() && b.hp > 0 && distance_squared(origin, center(b.footprint)) <= range
        })
        .map(|b| (b.id, center(b.footprint)))
        .collect();
        // The bell is the owner's order: a person's first ring takes over the
        // marked villagers already inside, and the all-clear lets them out.
        if !self.economy.town_bells.contains(&building)
            && !self.diplomacy.conquests.ai_seats.contains(&player)
        {
            for &(shelter, _) in &shelters {
                let marked =
                    |b: &crate::GameBuilding| b.garrison.iter().any(|g| g.intent.called_out());
                if self.economy.buildings.get(&shelter).is_some_and(marked)
                    && let Some(b) = self.building_mut(shelter)
                {
                    for held in b.garrison.iter_mut().filter(|g| g.intent.called_out()) {
                        held.intent.bell = Some(building);
                    }
                    self.economy.town_bells.insert(building);
                }
            }
            // So do those an office has sent that are still walking.
            for (&unit, intent) in self.economy.shelter_intents.iter_mut() {
                let target = self.economy.garrison_orders.get(&unit);
                if intent.called_out()
                    && target.is_some_and(|at| shelters.iter().any(|&(id, _)| id == *at))
                {
                    intent.bell = Some(building);
                    self.economy.town_bells.insert(building);
                }
            }
            // Nobody left to call in must not read as the all-clear below.
            if self.economy.town_bells.contains(&building) {
                return self.ring_in(player, origin, range, building, shelters);
            }
        }
        if self.economy.town_bells.remove(&building) {
            let pending: Vec<_> = self
                .economy
                .shelter_intents
                .iter()
                .filter_map(|(&unit, intent)| {
                    (intent.bell == Some(building)).then_some((unit, *intent))
                })
                .collect();
            let mut releasing = !pending.is_empty();
            for (unit, intent) in pending {
                if self.issue_stop(player, unit).is_ok() {
                    self.resume_sheltered_work(player, unit, intent);
                }
            }
            let holds_bell_villagers = |world: &Self, id| {
                world.building(id).is_some_and(|shelter| {
                    shelter
                        .garrison
                        .iter()
                        .any(|occupant| occupant.intent.bell == Some(building))
                })
            };
            for &(id, _) in &shelters {
                if holds_bell_villagers(self, id) {
                    releasing = true;
                    self.release_matching(
                        id,
                        |occupant| occupant.intent.bell == Some(building),
                        true,
                    );
                    if holds_bell_villagers(self, id) {
                        self.economy.town_bells.insert(building);
                    }
                }
            }
            // Villagers may already have left by another command.
            if releasing {
                return Ok(());
            }
        }

        self.ring_in(player, origin, range, building, shelters)
    }

    /// Sends the villagers around the bell of `building` into `shelters`.
    fn ring_in(
        &mut self,
        player: PlayerId,
        origin: aoe_core::TileCoord,
        range: u64,
        building: EntityId,
        shelters: Vec<(EntityId, aoe_core::TileCoord)>,
    ) -> Result<(), EconomyError> {
        let rect = TileRect::from_xywh(
            origin.x - BELL_RANGE,
            origin.y - BELL_RANGE,
            2 * BELL_RANGE + 1,
            2 * BELL_RANGE + 1,
        );
        let mut villagers = self.query_standing(rect).0;
        villagers.retain(|u| {
            u.player == player
                && u.kind == UnitKind::Villager
                && u.hp > 0
                && !self.economy.garrison_orders.contains_key(&u.id)
                && distance_squared(origin, u.position.tile_floor()) <= range
        });
        villagers.sort_unstable_by_key(|u| u.id);
        let mut candidates = shelters;
        for villager in villagers {
            let tile = villager.position.tile_floor();
            candidates.sort_unstable_by_key(|&(id, at)| (distance_squared(tile, at), id));
            for &(id, _) in &candidates {
                if self.issue_garrison(player, villager.id, id).is_ok() {
                    self.economy.town_bells.insert(building);
                    self.economy
                        .shelter_intents
                        .entry(villager.id)
                        .or_default()
                        .bell = Some(building);
                    break;
                }
            }
        }
        Ok(())
    }

    /// Rings again the saved bells whose Town Center is still complete.
    pub(crate) fn restore_town_bells(&mut self, saved: &[EntityId]) {
        let complete = |id: &EntityId| {
            self.economy
                .buildings
                .get(id)
                .is_some_and(|b| b.kind == BuildingKind::TownCenter && b.is_complete())
        };
        let rung: Vec<EntityId> = saved.iter().copied().filter(complete).collect();
        self.economy.town_bells.extend(rung);
    }
}
