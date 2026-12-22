//! A ring is square, but the weapon chooses by distance.
use super::{at, look};
use crate::{BuildingKind, GameWorld};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

#[test]
fn the_next_ring_can_beat_a_corner_and_a_nearby_building() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, false);
    let player = PlayerId(0);
    let theirs = PlayerId(1);
    let origin = at(100, 100);
    let ours = world.spawn_militia(player, origin).unwrap();
    let corner = world.spawn_militia(theirs, at(127, 127)).unwrap();
    let edge = world.spawn_militia(theirs, at(128, 100)).unwrap();
    let tied = world.spawn_militia(theirs, at(100, 128)).unwrap();
    let house = world
        .insert_building(
            theirs,
            BuildingKind::House,
            TileRect::from_xywh(104, 104, 2, 2),
            true,
        )
        .unwrap();
    let members = [corner, edge, tied, house];
    assert!(world.hold_clash(&[ours], &members));
    let battle = *world.combat.held.members.get(&ours).unwrap();
    let field = world.battle_field(battle);
    assert_eq!(world.field_enemy(&field, player, origin, false), Some(edge));
    assert_eq!(world.field_enemy(&field, player, origin, true), Some(house));
    // The same index serves the next blows. A casualty cannot win a tie.
    for fallen in [edge, tied, corner] {
        let index = world.lookup[&fallen];
        world.units[index].state.hp = 0;
        for ram in [false, true] {
            assert_eq!(
                world.field_enemy(&field, player, origin, ram),
                world.nearest_enemy(player, origin, &members, ram)
            );
        }
    }
}
