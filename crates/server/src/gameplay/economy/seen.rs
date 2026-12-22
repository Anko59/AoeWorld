//! Which buildings a viewer is shown.
use super::super::sight::Sight;
use super::wire_building_state;
use aoe_core::{EntityId, PlayerId, TileRect};
use aoe_protocol::GameplayBuildingState;
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

pub(in crate::gameplay) fn building_in_camera(
    state: &GameplayBuildingState,
    player: PlayerId,
    region: TileRect,
) -> bool {
    state.player == player
        || (state.footprint.min.x < region.max.x
            && state.footprint.max.x > region.min.x
            && state.footprint.min.y < region.max.y
            && state.footprint.max.y > region.min.y)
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
        .filter_map(|b| {
            let state = wire_building_state(&b, None);
            camera
                .is_none_or(|region| building_in_camera(&state, player, region))
                .then_some((state.id, state))
        })
        .collect()
}
