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

/// Whether a tree at (100, 10) may be chosen by a villager at (60, 10), and
/// whether an order to go there is refused.
fn tree(world: &mut GameWorld) -> (bool, bool) {
    let worker = world
        .spawn_kind(PlayerId(0), UnitKind::Villager, at(60, 10))
        .unwrap();
    let tree = TileCoord::new(100, 10);
    let (answers, read) = reading(world, |w| {
        (
            w.walking_resource_reachable(worker, tree),
            w.walking_resource_refused(worker, tree),
        )
    });
    assert!(read <= SHORT, "{read}");
    answers
}

#[test]
fn a_tree_over_a_long_way_round_is_no_choice_but_still_a_valid_order() {
    assert_eq!(tree(&mut walled(100)), (true, false), "a short way round");
    assert_eq!(tree(&mut walled(3_000)), (false, false), "a long one");
    let mut world = walled(100);
    for d in -6..=6 {
        for (x, y) in [(d, -6), (d, 6), (-6, d), (6, d)] {
            block(&mut world, 100 + x, 10 + y);
        }
    }
    assert_eq!(tree(&mut world), (false, true), "a closed ring round it");
}
