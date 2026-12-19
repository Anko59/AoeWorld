use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};

#[test]
fn minimap_counts_every_actor_independent_of_order() {
    let actors = (0..70000).map(|i| (42, PlayerId((i % 3) as u16)));
    let expected = vec![(42, PlayerId(2), 70000)];
    assert_eq!(layer(PlayerId(2), actors.clone()), expected);
    assert_eq!(layer(PlayerId(2), actors.rev()), expected);
}

#[test]
fn minimap_uses_world_sight_for_both_layers() {
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    for (player, x) in [(PlayerId(0), 20), (PlayerId(0), 800), (PlayerId(1), 950)] {
        let at = WorldPosition::from_tile_center(TileCoord::new(x, 20)).unwrap();
        world.spawn_unit(player, at).unwrap();
        world
            .place_town_center(player, TileCoord::new(x, 40))
            .unwrap();
    }
    world.advance();
    for (disabled, expected) in [(false, 2), (true, 3)] {
        world.set_fog_disabled(disabled);
        let GameplayServerMessage::Minimap { units, buildings } = overview(&world, PlayerId(0))
        else {
            unreachable!()
        };
        for layer in [units, buildings] {
            assert_eq!(layer.len(), expected);
            assert_eq!(layer[1].0 % 256, 200);
        }
    }
}
