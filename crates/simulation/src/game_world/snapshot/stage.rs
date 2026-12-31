//! A stage: what is on the map at one tick, as a plain list (#1109, step 5).
//!
//! The nightly benchmark game stores its stages this way, not as a save. A save holds the
//! engine's whole state in a format whose version changes with the code. A list of players,
//! finished buildings, units and used-up trees and mines can be laid on the map again by any later
//! code, so a stored stage outlives the save format. The AI seats start again from the list: their thinking is not stored,
//! only what they built and trained.
use crate::{Age, BuildingKind, GameWorld, PlayerId, Stockpile, Tech, UnitKind};
use aoe_core::{TileRect, WorldPosition};
use aoe_map::ResourceOverlaySnapshot;
use serde::{Deserialize, Serialize};

/// The version of the list's own shape: a reader refuses a stored list of another version, and
/// the stage is played again.
pub const STAGE_VERSION: u16 = 1;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StageList {
    pub version: u16,
    pub tick: u64,
    /// What was taken from each tree, bush and mine, as a save keeps it. Without it a wood
    /// stands whole again, with the villagers and camps of its clearings shut in among the trees.
    pub resources: Option<ResourceOverlaySnapshot>,
    pub players: Vec<StagePlayer>,
    pub buildings: Vec<StageBuilding>,
    pub units: Vec<StageUnit>,
    /// Who played which civilisation, by id and catalogue (`civilisations.rs`).
    #[serde(default)]
    pub civilisations: Option<super::CivilisationRefs>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StagePlayer {
    pub player: PlayerId,
    pub age: Age,
    pub stockpile: Stockpile,
}

/// A finished building; foundations are not listed.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StageBuilding {
    pub player: PlayerId,
    pub kind: BuildingKind,
    pub footprint: TileRect,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StageUnit {
    pub player: PlayerId,
    pub kind: UnitKind,
    pub position: WorldPosition,
}

/// What `apply_stage_list` laid on the map, and what found no room.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StageApplied {
    /// Trees, bushes and mines laid as the list left them.
    pub resources_placed: usize,
    /// Those of a list of another map, or for a world that is not empty. A match
    /// from such a list does not start (`HeadlessMatch::from_stage`).
    pub resources_skipped: usize,
    pub buildings_placed: usize,
    pub buildings_skipped: usize,
    /// Units placed, the moved ones included.
    pub units_placed: usize,
    /// Units whose own tile had no room (a building now stands there, the unit was sheltered in
    /// one, or it was aboard a ship): placed on the nearest free tile instead (#1268).
    pub units_moved: usize,
    pub units_skipped: usize,
}

fn ages(age: Age) -> &'static [Tech] {
    match age {
        Age::Dark => &[],
        Age::Feudal => &[Tech::FeudalAge],
        Age::Castle => &[Tech::FeudalAge, Tech::CastleAge],
        Age::Imperial => &[Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge],
    }
}

fn rect_key(rect: &TileRect) -> (i32, i32, i32, i32) {
    (rect.min.x, rect.min.y, rect.max.x, rect.max.y)
}

impl GameWorld {
    /// The stage of this world now: every player, every finished building, every unit and every
    /// resource somebody took from, sorted so that one world always gives the same list. The
    /// reader of a stored list compares the map, so the resources name none.
    pub fn stage_list(&self) -> StageList {
        let mut players: Vec<StagePlayer> = self
            .economy
            .players
            .iter()
            .map(|(&player, state)| StagePlayer {
                player,
                age: state.age,
                stockpile: state.stockpile,
            })
            .collect();
        players.sort_by_key(|player| player.player);
        let mut buildings: Vec<StageBuilding> = self
            .buildings()
            .filter(|building| building.state == crate::ConstructionState::Complete)
            .map(|building| StageBuilding {
                player: building.player,
                kind: building.kind,
                footprint: building.footprint,
            })
            .collect();
        buildings.sort_by_key(|b| (b.player, b.kind as u16, rect_key(&b.footprint)));
        let mut units: Vec<StageUnit> = self
            .units()
            .filter(|unit| unit.kind != UnitKind::King || unit.hp > 0)
            .filter(|unit| !self.is_deserter(unit.id))
            .map(|unit| StageUnit {
                player: unit.player,
                kind: unit.kind,
                position: unit.position,
            })
            .collect();
        // A seated King is off the map. A position inside the building
        // identifies the capital even after the players are shuffled.
        for seat in &players {
            if let Some((_, Some(home))) = self.king(seat.player)
                && let Some(building) = self.building(home)
                && let Ok(position) = WorldPosition::from_tile_center(building.footprint.min)
            {
                units.push(StageUnit {
                    player: seat.player,
                    kind: UnitKind::King,
                    position,
                });
            }
        }
        units.sort_by_key(|u| (u.player, u.kind as u16, u.position.x, u.position.y));
        StageList {
            version: STAGE_VERSION,
            tick: self.tick().0,
            resources: self.resource_snapshot([0; 32]),
            players,
            buildings,
            units,
            civilisations: self.civilisation_refs(),
        }
    }

    /// Lays `list` on this world: each player's age and stockpile, each building finished, each
    /// unit. Meant for a world of the same map with nothing on it. A unit whose tile has no room
    /// goes to the nearest free tile, as a restored save's does; a building, or a unit with no free
    /// tile near, is counted as skipped, not an error.
    pub fn apply_stage_list(&mut self, list: &StageList) -> StageApplied {
        self.count_housing_once(|world| world.lay(list))
    }

    fn lay(&mut self, list: &StageList) -> StageApplied {
        let mut applied = StageApplied::default();
        // Before all else: a felled tree is the ground a camp or a villager now stands on.
        if let Some(resources) = &list.resources {
            let taken = resources.changes.len();
            match self.restore_resources(resources, resources.map_content_hash, &|| false) {
                Ok(()) => applied.resources_placed = taken,
                Err(_) => applied.resources_skipped = taken,
            }
        }
        // Buildings first: inserting a player's first building gives it its economy.
        for building in &list.buildings {
            match self.insert_building(building.player, building.kind, building.footprint, true) {
                Ok(_) => applied.buildings_placed += 1,
                Err(_) => applied.buildings_skipped += 1,
            }
        }
        // A player with no building left has no economy to set: its stockpile is not kept.
        for player in &list.players {
            for tech in ages(player.age) {
                self.complete_research(player.player, *tech, &mut Vec::new());
            }
            if let Some(state) = self.economy.players.get_mut(&player.player) {
                state.stockpile = player.stockpile;
                state.clear_funded_shortage();
            }
            self.refresh_population_cap(player.player);
        }
        for unit in &list.units {
            if unit.kind == UnitKind::King
                && self.king(unit.player).is_none()
                && let Some(home) = self.building_at_tile(unit.position.tile_floor())
                && self
                    .building(home)
                    .is_some_and(|b| b.player == unit.player && b.kind.admits(UnitKind::King))
                && let Ok(king) = self.spawn_placed(unit.player, unit.kind, unit.position)
            {
                self.shelter_restored(king, home, Default::default());
                applied.units_placed += 1;
                continue;
            }
            if self
                .spawn_kind(unit.player, unit.kind, unit.position)
                .is_ok()
            {
                applied.units_placed += 1;
                continue;
            }
            let tile = unit.position.tile_floor();
            let around = TileRect::new(tile, aoe_core::TileCoord::new(tile.x + 1, tile.y + 1));
            match self.spawn_nearest(unit.player, unit.kind, around) {
                Ok(_) => {
                    applied.units_placed += 1;
                    applied.units_moved += 1;
                }
                Err(_) => applied.units_skipped += 1,
            }
        }
        applied
    }
}

#[cfg(test)]
mod tests;
