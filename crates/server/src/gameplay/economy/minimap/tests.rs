use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};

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
        let GameplayServerMessage::Minimap {
            units,
            buildings,
            forces,
        } = overview(&world, PlayerId(0))
        else {
            unreachable!()
        };
        // The one foreign man is reported only where he is seen; own men never are.
        assert_eq!(forces.len(), expected - 2);
        for layer in [units, buildings] {
            assert_eq!(layer.len(), expected);
            assert_eq!(layer[1].0 % 256, 200);
        }
    }
}
