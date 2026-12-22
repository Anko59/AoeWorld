use super::*;
use crate::UnitKind;
use aoe_core::{PlayerId, TileCoord, WorldConfig};

#[test]
fn a_skirmisher_whose_shot_is_taken_looks_for_a_second_shot_at_range() {
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let mut world = GameWorld::new(WorldConfig::default()).unwrap();
    world.set_fog_disabled(true);
    let id = world
        .spawn_kind(PlayerId(0), UnitKind::Skirmisher, at(90))
        .unwrap();
    let enemy = world.spawn_villager(PlayerId(1), at(100)).unwrap();
    let goal = world.attack_goal(enemy, PlayerId(0)).unwrap();
    let mut shot = world.attack_search(id, &goal).unwrap();
    let first = shot.destination.unwrap();
    assert_eq!(first, at(96));
    assert!(shot.free_spot);
    shot.spares = world.spare_spots(id, &goal, first);
    assert_eq!(shot.spares, [None; SPARE_SPOTS]);
    world.spawn_villager(PlayerId(0), first).unwrap();
    world.combat.prefetched.insert(id, (goal, shot));
    let second = world.attack_search(id, &goal).unwrap().destination.unwrap();
    assert_ne!(second, first);
    assert!(world.interaction_point_free(id, second));
    let unit = world.unit(id).unwrap();
    let (min, range) = world.native_attack_ranges(unit.player, &world.unit_state_stats(&unit));
    assert!(min > 0);
    assert!((min * min..=range * range).contains(&goal.distance_squared(second)));
}
