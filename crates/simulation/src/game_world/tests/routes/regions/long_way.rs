//! A way round so long that no step may read all of it (#2434).
use super::*;
use aoe_map::{ResourceKind, ResourceNode};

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

/// Trees and gold are held by the map, and this one is wide enough.
fn far_site(kind: ResourceKind, neighbours: i32) -> (GameWorld, Vec<ResourceNode>) {
    let mut world = crate::game_world::tests::far_orders::wide_world();
    world.set_fog_disabled(true);
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    overlay
        .add_footprint(TileRect::from_xywh(80, 0, 1, 3_000))
        .unwrap();
    let nodes = (0..=neighbours)
        .map(|n| ResourceNode::starting(TileCoord::new(100 + 2 * n, 10), kind).unwrap())
        .inspect(|&node| overlay.insert_starting_resource(generator, node).unwrap())
        .collect();
    (world, nodes)
}

#[test]
fn one_miner_too_many_takes_the_next_gold_over_a_long_way_round_too() {
    let (mut world, gold) = far_site(ResourceKind::Gold, 1);
    let targets: Vec<_> = (0..=crate::game_world::economy::GOLD_MINERS_PER_TILE)
        .map(|n| {
            let miner = world
                .spawn_kind(PlayerId(0), UnitKind::Villager, at(60, 4 + 2 * n as i32))
                .unwrap();
            assert!(!world.walking_resource_reachable(miner, gold[1].tile));
            world.issue_gather(PlayerId(0), miner, gold[0].id).unwrap();
            world.gather_target(miner)
        })
        .collect();
    let (last, first) = targets.split_last().unwrap();
    assert!(first.iter().all(|&target| target == Some(gold[0].id)));
    assert_eq!(*last, Some(gold[1].id));
}

/// The line between the ends is short, so a trip timed by it would pass
/// through the wall.
#[test]
fn a_long_way_round_is_never_a_timed_trip() {
    for (end, timed) in [(100, true), (3_000, false)] {
        let mut world = walled(end);
        world.set_human_seats(&[PlayerId(1)]);
        world.set_unwatched_trips(true);
        let worker = world
            .spawn_kind(PlayerId(0), UnitKind::Villager, at(60, 10))
            .unwrap();
        let (order, read) = reading(&mut world, |w| w.issue_commute(worker, at(100, 10)));
        assert!(order.is_ok(), "{order:?}");
        assert!(read <= 2 * SHORT, "{read}");
        assert_eq!(world.economy.commuting.contains_key(&worker), timed);
    }
}
