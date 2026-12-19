use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};

#[test]
fn minimap_counts_every_actor_independent_of_order() {
    let actors = (0..70000).map(|i| (42, PlayerId((i % 3) as u16)));
    let expected = vec![
        (42, PlayerId(0), 23334),
        (42, PlayerId(1), 23333),
        (42, PlayerId(2), 23333),
    ];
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

#[test]
fn minimap_does_not_make_one_town_from_two_players() {
    let mut world = GameWorld::new(WorldConfig::new(16384, 16384, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    for player in [PlayerId(0), PlayerId(1)] {
        for x in [10, 20, 30] {
            world
                .place_town_center(player, TileCoord::new(x, 10 + i32::from(player.0) * 10))
                .unwrap();
        }
    }
    let GameplayServerMessage::Minimap { buildings, .. } = overview(&world, PlayerId(0)) else {
        unreachable!()
    };
    assert_eq!(buildings, [(0, PlayerId(0), 3), (0, PlayerId(1), 3)]);
}

#[test]
fn minimap_layer_overflow_preserves_coverage_without_pooling_owners() {
    let all = (0..=u16::MAX).map(|cell| (cell, PlayerId(0)));
    let entries = layer(PlayerId(1), all.chain([(0, PlayerId(1))]));
    assert_eq!(entries.len(), 65536);
    assert_eq!(entries[0], (0, PlayerId(1), 1));
    assert_eq!(entries[65535], (65535, PlayerId(0), 1));
}
