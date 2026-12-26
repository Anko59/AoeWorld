//! Shared worlds and observers for the fog cycle tests.
use crate::game_world::snapshot::AnimalRecord;
use crate::{AnimalKind, BuildingKind, Facing, GameWorld};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap()
}

pub(super) fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

pub(super) fn house(w: &mut GameWorld, player: u16, x: i32, y: i32, complete: bool) -> EntityId {
    let footprint = TileRect::from_xywh(x, y, 2, 2);
    w.insert_building(PlayerId(player), BuildingKind::House, footprint, complete)
        .unwrap()
}

pub(super) fn sheep(w: &mut GameWorld, x: i32, y: i32, owner: Option<u16>) {
    let animal = AnimalRecord {
        id: EntityId(w.next_entity_id as u32),
        kind: AnimalKind::Sheep,
        owner: owner.map(PlayerId),
        hp: 7,
        hp_quarters: 0,
        position: at(x, y),
        food_remaining: 100,
        facing: Facing::South,
        home: at(x, y),
        graze: None,
        returning: false,
        speed_carry: 0,
    };
    assert!(w.restore_animal(&animal));
}

pub(super) fn watchers(w: &GameWorld) -> BTreeMap<EntityId, BTreeSet<PlayerId>> {
    w.vision
        .building_watchers
        .iter()
        .map(|(id, watched)| (*id, watched.watchers.iter().copied().collect()))
        .collect()
}

/// Units, buildings and animals that observe now.
pub(super) fn observers(w: &GameWorld) -> usize {
    (0..w.next_entity_id)
        .filter(|id| w.vision.observers.get(&EntityId(*id as u32)).is_some())
        .count()
}
