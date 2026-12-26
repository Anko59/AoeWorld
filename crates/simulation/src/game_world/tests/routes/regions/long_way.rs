//! A way round so long that no step may read all of it (#2434).
use super::*;

/// What one question reads at most.
const SHORT: u64 = 64;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn block(world: &mut GameWorld, x: i32, y: i32) {
    world.economy.blocked_tiles.insert(TileCoord::new(x, y));
}

/// A wall between x = 60 and x = 100 from the north edge down to `end`.
/// South of it both sides are one land.
fn walled(end: i32) -> GameWorld {
    let mut world = GameWorld::new(WorldConfig::new(512, 4_096, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    for y in 0..end {
        block(&mut world, 80, y);
    }
    world
}

/// The answer and how many pieces of land were read for it.
fn reading<T>(world: &mut GameWorld, ask: impl FnOnce(&mut GameWorld) -> T) -> (T, u64) {
    let before = world.region_stats().searched;
    let answer = ask(world);
    (answer, world.region_stats().searched - before)
}

#[test]
fn an_attacker_sets_out_on_a_long_way_round_without_reading_it() {
    let mut world = walled(3_000);
    let archer = world
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(60, 10))
        .unwrap();
    let target = world
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(100, 10))
        .unwrap();
    let goal = world.attack_goal(target, PlayerId(0)).unwrap();
    let (search, read) = reading(&mut world, |w| w.attack_search(archer, &goal).unwrap());
    assert!(search.far && search.destination.is_some());
    assert!(read <= SHORT, "{read}");
    // The way exists, and to be sure of it takes far more.
    let (whole, read) = reading(&mut world, |w| {
        let ends = [(60, 10), (100, 10)].map(|(x, y)| TileCoord::new(x, y));
        w.land_reachable(PlayerId(0), aoe_map::LandBucket::Small, ends[0], ends[1])
    });
    assert_eq!(whole, Ok(true));
    assert!(read > SHORT, "{read}");
}

/// The place nearest to somebody inside closed walls is inside too. A short
/// search cannot tell that no way leads there, and the order was refused on its
/// way though the archer can shoot over the wall from outside.
#[test]
fn an_archer_shoots_over_a_closed_wall_from_the_side_it_can_reach() {
    let mut world = walled(4_096);
    // A fence before the wall: too long a way round for the search by tiles,
    // a short one for the search by regions.
    for y in 0..60 {
        block(&mut world, 50, y);
    }
    let archer = world
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(45, 10))
        .unwrap();
    let target = world
        .spawn_kind(PlayerId(1), UnitKind::Villager, at(82, 10))
        .unwrap();
    let goal = world.attack_goal(target, PlayerId(0)).unwrap();
    let (search, read) = reading(&mut world, |w| w.attack_search(archer, &goal).unwrap());
    assert!(search.far, "the fence is too long for the search by tiles");
    assert!(read <= 2 * SHORT, "{read}");
    assert_eq!(world.issue_attack(PlayerId(0), archer, target), Ok(()));
    let place = world.movement_order(archer).expect("on its way");
    assert!(place.destination.tile_floor().x < 80, "{place:?}");
    let unhurt = world.unit(target).unwrap().hp;
    let hit = (0..6_000).any(|_| {
        world.advance();
        world.unit(target).is_none_or(|u| u.hp < unhurt)
    });
    assert!(
        hit,
        "{:?}",
        world.unit(archer).unwrap().position.tile_floor()
    );
}
