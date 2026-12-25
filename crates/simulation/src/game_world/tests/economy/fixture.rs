pub(crate) use crate::game_world::terrain_fixtures::{flat_fixture, flat_fixture_seeded};

/// Survey legal build sites without leaving an observer that could mask
/// construction sight. Economy fixtures still place through ordinary orders.
pub(crate) fn survey(
    world: &mut crate::GameWorld,
    player: aoe_core::PlayerId,
    center: aoe_core::TileCoord,
    radius: u8,
) {
    // Reserve an ordinary transient ID: observer storage is dense by the
    // sequential entity allocator, so a sentinel ID would allocate 64 GiB.
    let observer = world.allocate_entity_id().expect("survey observer id");
    world.update_observer(observer, Some((player, center, radius)));
    world.update_observer(observer, None);
}

/// Keep exact physical steps and exercise the AI route policy in the
/// presence of a spectator. This isolates routing from movement stride.
pub(crate) fn watch_ai_march(world: &mut crate::GameWorld) {
    let player = aoe_core::PlayerId(1);
    world.set_local_approach(0);
    world.set_human_seats(&[player]);
    world.set_human_views(&[crate::HumanView {
        player,
        region: aoe_core::TileRect::from_xywh(
            0,
            0,
            world.config.width_tiles,
            world.config.height_tiles,
        ),
        unit_zoom: true,
    }]);
}
