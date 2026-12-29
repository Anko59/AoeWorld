use super::*;
use aoe_core::{PlayerId, TileRect, WorldConfig};

#[test]
fn a_new_gap_invalidates_a_melee_search_that_never_reached_the_ring() {
    let mut world = GameWorld::new(WorldConfig::default()).unwrap();
    world.set_fog_disabled(true);
    let from = WorldPosition::from_tile_center(TileCoord::new(80, 100)).unwrap();
    let id = world
        .spawn_kind(PlayerId(0), UnitKind::Militia, from)
        .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(150, 100)).unwrap();
    let target = world
        .spawn_kind(PlayerId(1), UnitKind::Militia, at)
        .unwrap();
    let goal = world.attack_goal(target, PlayerId(0)).unwrap();
    for y in 40..160 {
        world.economy.blocked_tiles.insert(TileCoord::new(90, y));
    }
    let first = world.attack_search(id, &goal).unwrap();
    assert!(first.far, "{first:?}");
    let unit = world.unit(id).unwrap();
    let ranges = world.native_attack_ranges(unit.player, &world.unit_state_stats(&unit));
    let reusable = |world: &GameWorld| {
        world.combat.crowds[&id].still_full(world, &unit, &goal, ranges, |_| panic!())
    };
    assert!(reusable(&world));
    let mut repeated = None;
    let second = world
        .attack_search_core(id, &goal, &mut repeated, None)
        .unwrap();
    assert!(repeated.is_none());
    assert_eq!(first.destination, second.destination);

    let gap = TileCoord::new(90, 100);
    world.economy.blocked_tiles.remove(&gap);
    world.collision_opened(TileRect::new(gap, TileCoord::new(91, 101)));
    assert!(!reusable(&world));
    let fresh = world.attack_search(id, &goal).unwrap();
    assert!(!fresh.far);
    assert!(fresh.destination.is_some());
}
