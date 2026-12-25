use super::*;
use crate::UnitKind;
use crate::game_world::combat::{SearchWait, approach::AttackSearch};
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

/// 300 against 300 on open ground, and one archer shut in between houses. The
/// searches of a whole tick were thrown away whenever a building fell
/// anywhere in the world, and then made one after another (#2436).
#[test]
fn a_fallen_building_costs_only_the_searches_it_may_change() {
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let mut sides = [Vec::new(), Vec::new()];
    for side in 0..2_u16 {
        for n in 0..300 {
            let x = 100 + if side == 0 { -9 - n / 20 } else { 9 + n / 20 };
            let id = world.spawn_kind(PlayerId(side), UnitKind::ManAtArms, at(x, 90 + n % 20));
            sides[usize::from(side)].push(id.unwrap());
        }
    }
    for side in 0..2 {
        for (n, &id) in sides[side].iter().enumerate() {
            let target = sides[1 - side][n % 40];
            world
                .issue_attack_in_combat_phase(PlayerId(side as u16), id, target)
                .unwrap();
        }
    }
    // The archer's pocket: no tile of it is in range of his target.
    for d in -3..=3 {
        for (x, y) in [(d, -3), (d, 3), (-3, d), (3, d)] {
            world
                .economy
                .blocked_tiles
                .insert(TileCoord::new(200 + x, 200 + y));
        }
    }
    let archer = world
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(200, 200))
        .unwrap();
    let foe = world
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(220, 200))
        .unwrap();
    world
        .issue_attack_in_combat_phase(PlayerId(0), archer, foe)
        .unwrap();
    let fighters: Vec<_> = sides.iter().flatten().copied().chain([archer]).collect();
    world.prefetch_attack_searches(&fighters, world.tick.0);
    let planned = world.combat.prefetched.len();
    assert!(planned > 500, "{planned} searches made ahead");
    let (_, search) = world.combat.prefetched.get(&archer).unwrap();
    assert!(search.may_need_breach());
    let opened = |x, y| TileRect::new(TileCoord::new(x, y), TileCoord::new(x + 1, y + 1));

    // Far from everybody, then in the middle of the open field: every place
    // found is still there.
    world.reopen_attack_plans(opened(20, 20));
    world.reopen_attack_plans(opened(100, 100));
    assert_eq!(world.combat.prefetched.len(), planned);
    assert!(world.combat.reopened.is_empty());

    // Who found every place round his enemy taken may find one on the ground
    // the building leaves. These few search again side by side.
    let mut waiting: Vec<_> = sides[0]
        .iter()
        .copied()
        .filter(|id| world.combat.prefetched.contains_key(id))
        .take(MIN_PREFETCH)
        .collect();
    waiting.sort_unstable();
    for (n, id) in waiting.iter().enumerate() {
        let (_, search) = world.combat.prefetched.get_mut(id).unwrap();
        if n % 2 == 0 {
            // Sent to a taken place, to choose again there.
            search.free_spot = false;
        } else {
            *search = AttackSearch {
                wait: Some(SearchWait::Crowded),
                ..AttackSearch::none()
            };
        }
    }
    world.reopen_attack_plans(opened(20, 20));
    assert!(world.combat.reopened.is_empty(), "too far off to matter");
    world.reopen_attack_plans(opened(100, 100));
    assert_eq!(world.combat.reopened, waiting);
    world.search_reopened(world.tick.0);
    assert_eq!(world.combat.prefetched.len(), planned);
    for id in &waiting {
        let (_, search) = world.combat.prefetched.get(id).unwrap();
        assert!(search.free_spot, "{id:?} finds a place in the open field");
    }

    // The house that shuts the archer in falls: he alone looks again.
    let gap = TileCoord::new(203, 200);
    world.economy.blocked_tiles.remove(&gap);
    world.collision_opened(opened(gap.x, gap.y));
    assert_eq!(world.combat.prefetched.len(), planned - 1);
    assert_eq!(world.combat.reopened, [archer]);
    world.search_reopened(world.tick.0);
    assert!(world.combat.reopened.is_empty());
    let goal = world.attack_goal(foe, PlayerId(0)).unwrap();
    let search = world.attack_search(archer, &goal).unwrap();
    assert!(search.destination.is_some(), "the gap leads out");

    // Closed ground may stand in any way: nothing is kept.
    world.collision_closed(opened(150, 150));
    assert!(world.combat.prefetched.is_empty());
}
