/// A production building's destination for newly trained units.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum RallyTarget {
    Ground(aoe_core::WorldPosition),
    Resource(u64),
    Building(aoe_core::EntityId),
    Animal(aoe_core::EntityId),
}

/// Last accepted location remains available if the target disappears.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RallyPoint {
    pub target: RallyTarget,
    pub position: aoe_core::WorldPosition,
    // Keep the food profession even after wildlife removes the empty carcass.
    animal_kind: Option<crate::AnimalKind>,
}

use super::super::{
    EconomyError, UnitKind,
    placement::{distance_squared, perimeter, position},
};
use crate::{GameWorld, GameWorldError, Terrain, TileVisibility};
use aoe_core::{EntityId, PlayerId};

impl GameWorld {
    /// Validates ownership and current sight before replacing the old rally.
    pub fn issue_set_rally(
        &mut self,
        player: PlayerId,
        id: EntityId,
        target: RallyTarget,
    ) -> Result<(), EconomyError> {
        let building = self.building(id).ok_or(EconomyError::UnknownEntity)?;
        if building.player != player {
            return Err(EconomyError::NotOwner);
        }
        if self.training_queue(player, building.kind).is_empty() {
            return Err(EconomyError::WrongUnitKind);
        }
        let point = match target {
            RallyTarget::Ground(p) => {
                if !self.config.valid_map_position(p) {
                    return Err(GameWorldError::InvalidPosition.into());
                }
                self.config.snap_ground_position(p)
            }
            RallyTarget::Resource(id) => {
                let Terrain::Map { generator, overlay } = &self.terrain else {
                    return Err(EconomyError::InvalidResource);
                };
                let node = overlay
                    .resource_by_id_with_cancel(generator, id, &|| false)
                    .map_err(GameWorldError::Environment)?
                    .filter(|n| overlay.resource_available(*n))
                    .ok_or(EconomyError::InvalidResource)?;
                if self.visibility(player, node.tile) == TileVisibility::Unexplored {
                    return Err(EconomyError::InvalidResource);
                }
                position(node.tile)?
            }
            RallyTarget::Building(id) => {
                let b = self
                    .building(id)
                    .filter(|b| b.player == player)
                    .ok_or(EconomyError::InvalidTarget)?;
                position(aoe_core::TileCoord::new(
                    (b.footprint.min.x + b.footprint.max.x) / 2,
                    (b.footprint.min.y + b.footprint.max.y) / 2,
                ))?
            }
            RallyTarget::Animal(id) => {
                let a = self.huntable(player, id)?;
                if a.food_remaining == 0 {
                    return Err(EconomyError::InvalidResource);
                }
                if a.owner != Some(player)
                    && self.visibility(player, a.position.tile_floor()) != TileVisibility::Visible
                {
                    return Err(EconomyError::InvalidTarget);
                }
                a.position
            }
        };
        let target = if matches!(target, RallyTarget::Ground(_)) {
            RallyTarget::Ground(point)
        } else {
            target
        };
        let animal_kind = match target {
            RallyTarget::Animal(id) => self.animal(id).map(|a| a.kind),
            _ => None,
        };
        self.building_mut(id)
            .ok_or(EconomyError::UnknownEntity)?
            .rally_point = Some(RallyPoint {
            target,
            position: point,
            animal_kind,
        });
        Ok(())
    }

    pub(super) fn apply_rally(&mut self, id: EntityId, rally: RallyPoint) {
        let Some(unit) = self.unit(id) else {
            return;
        };
        let human = self.vision.human_seats.contains(&unit.player);
        // Paid reinforcements, including Engineers, already belong to their company.
        if human && self.captain_of(id).is_some() {
            return;
        }
        self.send_to_flag(unit, rally);
        // Starting a walk releases a guard. Hand him over only afterwards.
        if human && self.soldier_role(unit.player, unit.kind).is_some() {
            if let RallyTarget::Building(castle) = rally.target
                && self.give_castle_guard(castle, id)
            {
                return;
            }
            // The owner's order outlasts the walk, even when a new Captain
            // takes stock of the idle soldiers nearby.
            self.economy.vassals.manual.insert(id);
            self.units[self.lookup[&id]].state.stance = aoe_core::CombatStance::StandGround;
        }
    }

    fn send_to_flag(&mut self, unit: crate::GameUnit, rally: RallyPoint) {
        let id = unit.id;
        let assigned = match rally.target {
            RallyTarget::Resource(node)
                if matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip) =>
            {
                self.gather_at_rally(id, node)
            }
            RallyTarget::Animal(animal) if unit.kind == UnitKind::Villager => {
                self.hunt_at_rally(id, animal, rally)
            }
            RallyTarget::Building(target) if unit.kind.builds() => {
                match self.building(target).filter(|b| b.player == unit.player) {
                    Some(b) if !b.is_complete() => {
                        self.issue_construct(unit.player, &[id], target).is_ok()
                    }
                    Some(b)
                        if b.kind == super::super::BuildingKind::Farm
                            && unit.kind == UnitKind::Villager =>
                    {
                        self.farm_at_rally(id, unit.player, target)
                    }
                    Some(b) if unit.kind == UnitKind::Villager => {
                        let (kind, footprint) = (b.kind, b.footprint);
                        self.work_at_finished_camp(id, target, kind, footprint)
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if assigned {
            return;
        }
        // Military units and workers unable to work this target still walk
        // beside the object, rather than trying to stand inside its blocker.
        if matches!(
            rally.target,
            RallyTarget::Resource(_) | RallyTarget::Animal(_)
        ) && self
            .approach_resource(id, rally.position.tile_floor())
            .is_ok()
        {
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].state.task = crate::UnitTask::Moving;
            }
            // It may stand on the spot already.
            self.rest_if_order_gone(id);
            return;
        }
        let destination = match rally.target {
            RallyTarget::Building(target) => {
                self.rally_entrance(unit, target).unwrap_or(rally.position)
            }
            _ => rally.position,
        };
        let _ = self.issue_move(id, destination);
    }

    pub(in crate::game_world::economy) fn rally_entrance(
        &self,
        unit: crate::GameUnit,
        target: EntityId,
    ) -> Option<aoe_core::WorldPosition> {
        self.building(target)
            .filter(|b| b.player == unit.player)
            .and_then(|b| {
                let mut tiles = perimeter(b.footprint);
                tiles.sort_by_key(|t| (distance_squared(unit.position.tile_floor(), *t), t.y, t.x));
                tiles.into_iter().find(|t| {
                    self.unit_tile_passable(unit.kind, *t, &|| false)
                        .unwrap_or(false)
                        && (!self.vision.human_seats.contains(&unit.player)
                            || self.soldier_role(unit.player, unit.kind).is_none()
                            || (!self.economy.blocked_tiles.contains(t)
                                && self.army_can_walk(
                                    unit.player,
                                    unit.kind,
                                    unit.position.tile_floor(),
                                    *t,
                                )))
                })
            })
            .and_then(|t| position(t).ok())
    }

    /// The camp was finished before this villager came: it does what the ones
    /// who built it do next. A Steward gives its own villagers their work.
    fn work_at_finished_camp(
        &mut self,
        id: EntityId,
        camp: EntityId,
        kind: super::super::BuildingKind,
        footprint: aoe_core::TileRect,
    ) -> bool {
        use super::super::BuildingKind::{LumberCamp, Mill, MiningCamp};
        let Some(player) = self.unit(id).map(|u| u.player) else {
            return false;
        };
        if !matches!(kind, LumberCamp | MiningCamp | Mill) || self.steward_employs(player, id) {
            return false;
        }
        self.after_building(id, player, camp, kind, footprint);
        self.economy.gatherers.contains_key(&id)
    }

    fn hunt_at_rally(&mut self, id: EntityId, animal: EntityId, rally: RallyPoint) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        if self.issue_hunt(unit.player, &[id], animal).is_ok() {
            return true;
        }
        if self.animal(animal).is_some_and(|a| a.food_remaining > 0) {
            return false;
        }
        let Some(kind) = rally.animal_kind else {
            return false;
        };
        self.next_food_animal(unit.player, rally.position.tile_floor(), kind, animal, id)
            .is_some_and(|next| self.issue_hunt(unit.player, &[id], next.id).is_ok())
    }

    fn gather_at_rally(&mut self, id: EntityId, node: u64) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        if self.issue_gather(unit.player, id, node).is_ok() {
            return true;
        }
        if self.resource_remaining(node) != Some(0) {
            return false;
        }
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return false;
        };
        let Some(old) = overlay
            .resource_by_id_with_cancel(generator, node, &|| false)
            .ok()
            .flatten()
        else {
            return false;
        };
        let next = if matches!(
            old.object,
            aoe_map::ObjectKind::ShoreFish | aoe_map::ObjectKind::DeepFish
        ) {
            self.nearest_fish(id, old.tile, old.id)
        } else {
            let radius = super::super::VILLAGE_RULES.replacement_radius_tiles;
            self.nearest_resource_matching(old.tile, old.kind, radius, Some(old.id), |node| {
                node.object == old.object
                    && !self.tree_is_crowded(node, None)
                    && self.walking_resource_in_place_of(id, old.tile, node.tile)
            })
            .or_else(|| {
                self.nearest_resource_matching(old.tile, old.kind, radius, Some(old.id), |node| {
                    node.object == old.object
                        && self.walking_resource_in_place_of(id, old.tile, node.tile)
                })
            })
        };
        if next.is_some_and(|next| self.issue_gather(unit.player, id, next.id).is_ok()) {
            return true;
        }
        // Woodcutters at work look farther than this. A Steward finds the next
        // job itself for whoever it has or can take on.
        if old.kind != aoe_map::ResourceKind::Wood || self.steward_employs(unit.player, id) {
            return false;
        }
        self.gather_on_from_spent(id, node);
        self.economy.gatherers.contains_key(&id)
    }
}

pub(in crate::game_world) fn hash_rally(
    hash: &mut crate::game_world::hash::Stream<'_>,
    rally: Option<RallyPoint>,
) {
    let Some(r) = rally else {
        hash.update(&[0]);
        return;
    };
    hash.update(&[1]);
    hash.update(&r.position.x.to_le_bytes());
    hash.update(&r.position.y.to_le_bytes());
    let (tag, id) = match r.target {
        RallyTarget::Ground(_) => (0, 0),
        RallyTarget::Resource(id) => (1, id),
        RallyTarget::Building(id) => (2, u64::from(id.0)),
        RallyTarget::Animal(id) => (3, u64::from(id.0)),
    };
    hash.update(&[tag]);
    hash.update(&id.to_le_bytes());
    if matches!(r.target, RallyTarget::Animal(_)) {
        hash.update(&[r.animal_kind.map_or(u8::MAX, |kind| kind as u8)]);
    }
}

mod farms;
#[cfg(test)]
mod tests;
