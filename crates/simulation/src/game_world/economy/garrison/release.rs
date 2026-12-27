use super::*;
use std::collections::BTreeSet;

/// How far round a building its occupants look for a free tile.
const EXIT_RINGS: i32 = 4;

/// The tiles round one building where somebody stands. They are read once for
/// everybody who leaves together: in a crowd each reading is long.
#[derive(Default)]
struct Exits(Option<BTreeSet<aoe_core::TileCoord>>);

impl GameWorld {
    /// `None` ejects all; `Some(id)` ejects one of this building's occupants.
    /// Blocked exits retain their occupants, so commands and destruction never lose units.
    pub fn issue_ungarrison(
        &mut self,
        player: PlayerId,
        building: EntityId,
        unit: Option<EntityId>,
    ) -> Result<(), EconomyError> {
        let shelter = self.building(building).ok_or(EconomyError::UnknownEntity)?;
        if shelter.player != player {
            return Err(EconomyError::NotOwner);
        }
        if self.building_garrison_capacity(&shelter) == 0 {
            return Err(EconomyError::WrongUnitKind);
        }
        if unit.is_some_and(|id| !shelter.garrison.iter().any(|g| g.unit.id == id)) {
            return Err(EconomyError::InvalidTarget);
        }
        self.release_matching(
            building,
            |occupant| unit.is_none_or(|id| id == occupant.unit.id),
            false,
        );
        Ok(())
    }

    pub(super) fn release_matching(
        &mut self,
        building: EntityId,
        mut matches: impl FnMut(&GarrisonedUnit) -> bool,
        resume: bool,
    ) {
        let Some(shelter) = self.building_mut(building) else {
            return;
        };
        let footprint = shelter.footprint;
        let occupants = std::mem::take(&mut shelter.garrison);
        let (mut retained, mut exits) = (Vec::new(), Exits::default());
        // They choose another farm once all the others are back at theirs.
        let mut displaced = Vec::new();
        for occupant in occupants {
            if occupant.unit.kind.is_councillor()
                || !matches(&occupant)
                || !self.eject_occupant(footprint, &occupant, false, &mut exits)
            {
                retained.push(occupant);
            } else if resume && self.sheltered_farm_taken(occupant.unit.id, occupant.intent) {
                displaced.push(occupant);
            } else if resume {
                self.resume_sheltered_work(occupant.unit.player, occupant.unit.id, occupant.intent);
            }
        }
        if let Some(shelter) = self.building_mut(building) {
            shelter.garrison = retained;
        } else {
            self.release_destroyed_garrison(building, footprint, retained, &mut Vec::new());
        }
        for GarrisonedUnit { unit, intent, .. } in displaced {
            self.resume_sheltered_work(unit.player, unit.id, intent);
        }
        self.refresh_garrison_fire(building);
        self.remember_changed_buildings();
    }

    fn eject_occupant(
        &mut self,
        footprint: TileRect,
        occupant: &GarrisonedUnit,
        forced: bool,
        exits: &mut Exits,
    ) -> bool {
        let grown = |margin| {
            TileRect::from_xywh(
                footprint.min.x - margin,
                footprint.min.y - margin,
                footprint.width() + 2 * margin,
                footprint.height() + 2 * margin,
            )
        };
        let taken = exits.0.get_or_insert_with(|| {
            let mut taken = BTreeSet::new();
            self.visit_units_in_rect(grown(EXIT_RINGS), |unit| {
                taken.insert(unit.position.tile_floor());
            });
            taken
        });
        // Local, canonical rings. Expanding four rings leaves room even when
        // the first exit is busy.
        let tile = (0..EXIT_RINGS)
            .flat_map(|margin| perimeter(grown(margin)))
            .find(|tile| {
                self.unit_tile_passable(occupant.unit.kind, *tile, &|| false)
                    .unwrap_or(false)
                    && !self.economy.blocked_tiles.contains(tile)
                    && !taken.contains(tile)
            })
            .or_else(|| {
                // Destruction may stack survivors on its newly opened footprint
                // when every other exit is busy, rather than leave units hidden.
                (footprint.min.y..footprint.max.y)
                    .flat_map(|y| {
                        (footprint.min.x..footprint.max.x)
                            .map(move |x| aoe_core::TileCoord::new(x, y))
                    })
                    .find(|tile| {
                        (self.tile_free(*tile) || forced && self.tile_passable(*tile))
                            && self
                                .unit_tile_passable(occupant.unit.kind, *tile, &|| false)
                                .unwrap_or(false)
                    })
            });
        let Some(at) = tile.and_then(|tile| position(tile).ok()) else {
            return false;
        };
        taken.insert(at.tile_floor());
        let mut state = occupant.unit;
        state.position = at;
        state.previous_position = at;
        if state.kind == UnitKind::Vassal {
            self.deactivate_vassal(state.id);
        }
        if state.kind == UnitKind::Governor {
            self.unseat_governor(state.id);
        }
        if state.kind == UnitKind::Steward {
            self.set_steward_town_center(state.id, None);
        }
        self.insert_map_unit(state, occupant.next_hit_tick);
        true
    }

    pub(crate) fn release_destroyed_garrison(
        &mut self,
        id: EntityId,
        footprint: TileRect,
        occupants: Vec<GarrisonedUnit>,
        changed: &mut Vec<EntityId>,
    ) {
        self.economy.occupied_garrisons.remove(&id);
        self.economy.garrison_timers.remove(id);
        let (mut retained, mut exits) = (Vec::new(), Exits::default());
        for occupant in occupants {
            if occupant.unit.kind == UnitKind::Governor {
                self.unseat_governor(occupant.unit.id);
            }
            if occupant.unit.kind == UnitKind::Steward {
                self.set_steward_town_center(occupant.unit.id, None);
            }
            if self.eject_occupant(footprint, &occupant, true, &mut exits) {
                if occupant.unit.kind.is_councillor() {
                    self.councillor_dies(&occupant);
                }
                changed.push(occupant.unit.id);
            } else {
                retained.push(occupant);
            }
        }
        if !retained.is_empty() {
            self.economy.ejections.insert(id, (footprint, retained));
        }
    }

    /// A captured Palace loses every seat inside it: each walks out onto the footprint and
    /// dies for its old owner, exactly as when the Palace is destroyed.
    pub(crate) fn councillors_die_with_capture(&mut self, id: EntityId) {
        let Some(building) = self.economy.buildings.get_mut(&id) else {
            return;
        };
        let footprint = building.footprint;
        let (seats, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut building.garrison)
            .into_iter()
            .partition(|occupant| occupant.unit.kind.is_councillor());
        building.garrison = rest;
        let mut exits = Exits::default();
        for seat in seats {
            if self.eject_occupant(footprint, &seat, true, &mut exits) {
                self.councillor_dies(&seat);
            }
        }
        self.refresh_garrison_fire(id);
    }

    pub(super) fn refresh_garrison_fire(&mut self, id: EntityId) {
        if self.building(id).is_some_and(|b| b.garrison.is_empty()) {
            self.economy.occupied_garrisons.remove(&id);
            self.economy.garrison_timers.remove(id);
            // Keep the building's reload tick across entry/ejection cycles.
            // Empty Town Centers skip target queries in advance_towers.
        }
    }
}
