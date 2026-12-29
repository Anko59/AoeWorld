//! Shared worlds and observers for the fog cycle tests.

use crate::{BuildingKind, GameWorld};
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

pub(super) fn watchers(w: &GameWorld) -> BTreeMap<EntityId, BTreeSet<PlayerId>> {
    w.vision
        .building_watchers
        .iter()
        .map(|(id, watched)| (*id, watched.watchers.iter().copied().collect()))
        .collect()
}
