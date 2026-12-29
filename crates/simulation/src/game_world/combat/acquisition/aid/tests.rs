use super::*;
use crate::UnitKind;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn battle() -> GameWorld {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    world
}

#[test]
fn the_same_enclosure_allows_an_archer_to_answer_across_the_wall() {
    let mut world = battle();
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let origin = at(100, 100);
    let sword = world.spawn_militia(own, origin).unwrap();
    let bow = world.spawn_kind(own, UnitKind::Archer, origin).unwrap();
    for x in 97_i32..=103 {
        for y in 97_i32..=103 {
            if (x - 100).abs().max((y - 100).abs()) == 3 {
                world
                    .insert_building(
                        own,
                        crate::BuildingKind::StoneWall,
                        aoe_core::TileRect::from_xywh(x, y, 1, 1),
                        true,
                    )
                    .unwrap();
            }
        }
    }

    let far = world.spawn_militia(enemy, at(115, 100)).unwrap();
    let near = world.spawn_militia(enemy, at(105, 100)).unwrap();
    for helper in [sword, bow] {
        assert!(!world.attack_spot_free(helper, far));
    }
    assert!(world.attack_spot_free(bow, near));
    assert!(!world.attack_spot_free(sword, near));
    for id in [far, near] {
        world
            .combat
            .ally_attacks
            .push((own, origin.tile_floor(), id));
    }
    let mut changed = Vec::new();
    world.answer_ally_attacks(&mut changed);
    assert_eq!(changed, [bow]);
    assert_eq!(world.unit(bow).unwrap().attack_target, Some(near));
}
