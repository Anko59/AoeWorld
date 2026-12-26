//! Which buildings a viewer is shown.
use super::super::sight::Sight;
use super::wire_building_state;
use aoe_core::{EntityId, PlayerId, TileRect};
use aoe_protocol::{BuildingKind, GameplayBuildingState};
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

pub(in crate::gameplay) fn building_in_camera(
    state: &GameplayBuildingState,
    player: PlayerId,
    region: TileRect,
) -> bool {
    state.player == player || overlaps(state.footprint, region)
}

pub(in crate::gameplay) fn overlaps(footprint: TileRect, region: TileRect) -> bool {
    footprint.min.x < region.max.x
        && footprint.max.x > region.min.x
        && footprint.min.y < region.max.y
        && footprint.max.y > region.min.y
}

/// The buildings a new view starts with, at most `limit`, and whether more
/// have to follow. What the camera shows comes first: a late player's own
/// roads and farms alone are more than one message holds, and a building in
/// front of him must not wait for them. Roads elsewhere come last.
pub(in crate::gameplay) fn first_buildings(
    world: &GameWorld,
    sight: Sight,
    region: TileRect,
    close: bool,
    limit: usize,
) -> (BTreeMap<EntityId, GameplayBuildingState>, bool) {
    let mut all = subscription_buildings(world, sight, close.then_some(region));
    if all.len() <= limit {
        return (all, false);
    }
    let mut order: Vec<_> = all
        .values()
        .map(|b| {
            let away = !overlaps(b.footprint, region);
            (away, away && b.kind == BuildingKind::Road, b.id)
        })
        .collect();
    order.sort_unstable();
    for (.., id) in order.split_off(limit) {
        all.remove(&id);
    }
    (all, true)
}

pub(in crate::gameplay) fn buildings(
    world: &GameWorld,
    player: PlayerId,
) -> BTreeMap<EntityId, GameplayBuildingState> {
    world
        .known_buildings(player)
        .iter()
        .map(|state| {
            (
                state.id,
                wire_building_state(state, (!world.fog_disabled()).then_some(player)),
            )
        })
        .collect()
}
pub(in crate::gameplay) fn subscription_buildings(
    world: &GameWorld,
    sight: impl Into<Sight>,
    camera: Option<TileRect>,
) -> BTreeMap<EntityId, GameplayBuildingState> {
    let sight = sight.into();
    let player = sight.player;
    if !sight.all && !world.fog_disabled() {
        return buildings(world, player);
    }
    world
        .buildings()
        .filter(|b| b.player == player || !b.is_unstarted())
        .filter(|b| b.player == player || camera.is_none_or(|region| overlaps(b.footprint, region)))
        .map(|b| (b.id, wire_building_state(&b, None)))
        .collect()
}
