//! The combat cases of `ai/tests/test_navigation.py`: soldiers walk short land
//! hops, and soldiers in a fight are not recalled to exploration.
use std::{cell::Cell, rc::Rc};

use aoe_sdk::{BuildingKind, UnitKind};

use super::{army_moves, populated, raider, spearmen, step};
use crate::blackboard::Blackboard;
use crate::brain::Brain;
use crate::config::Config;
use crate::geometry::dist;
use crate::tests::fake::{FakeWorld, base, building, enemy, soldier};
use crate::tests::play::play;

#[test]
fn test_engaging_soldiers_are_not_recalled_to_exploration_in_the_same_decision() {
    let (mut units, buildings) = base(12);
    units.extend(spearmen(300, 14, (150, 150)));
    let mut world = populated(units, buildings, 27, 40);
    world.enemies = vec![enemy(900, UnitKind::Spearman, (153, 150))];
    let seat = play(&world, &mut Brain::new(Config::default()), &[]);
    assert!(seat.attacks().iter().any(|a| a.0 >= 300));
    assert!(seat.moves().iter().all(|m| m.0 < 300));
}

#[test]
fn test_far_rally_uses_short_land_hops_and_keeps_a_pause() {
    let (mut units, buildings) = base(12);
    units.push(soldier(300, (200, 55)));
    let world = |tick: u64| {
        let mut world = populated(units.clone(), buildings.clone(), 14, 30);
        world.tick = tick;
        world
    };
    let mut brain = Brain::new(Config::default());
    let seat = play(&world(100), &mut brain, &[]);
    let hops: Vec<_> = army_moves(&seat)
        .into_iter()
        .filter(|m| m.0 == 300)
        .collect();
    assert_eq!(hops.len(), 1);
    assert!(dist((200, 55), hops[0].1) <= 48.0);
    let seat = play(&world(120), &mut brain, &[]);
    assert!(army_moves(&seat).iter().all(|m| m.0 != 300));
    let mut blocked: FakeWorld = world(300);
    blocked.disconnected = true;
    let seat = play(&blocked, &mut brain, &[]);
    assert!(army_moves(&seat).iter().all(|m| m.0 != 300));
}

/// Raiders at a second town that nobody can walk to: the questions asked of
/// the world follow the raiders, not the raiders times the soldiers.
#[test]
fn a_squad_asks_once_about_raiders_it_cannot_reach() {
    let asked = |soldiers: u32| {
        let (mut units, mut buildings) = base(3);
        buildings.push(building(600, BuildingKind::TownCenter, (145, 150)));
        units.extend((0..soldiers).map(|id| soldier(300 + id, (145, 146))));
        let mut world = FakeWorld::new(units, buildings);
        world.enemies = vec![raider(800, (61, 52))];
        let across = |id: u32| enemy(900 + id, UnitKind::Pikeman, (156, 140 + id as i32));
        world.enemies.extend((0..20).map(across));
        world.route_fn = Some(Box::new(|from, to| {
            ((from.0 < 152) == (to.0 < 152)).then(|| FakeWorld::straight(from, to))
        }));
        let count = Rc::new(Cell::new(0));
        let counter = count.clone();
        world.known_fn = Some(Box::new(move |_| {
            counter.set(counter.get() + 1);
            true
        }));
        let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());
        assert!(sent.attacks().iter().all(|(_, target)| *target < 900));
        count.get()
    };
    let (few, many) = (asked(5), asked(200));
    assert!(
        many < few + 200,
        "200 soldiers asked {many} times, 5 asked {few} times"
    );
}

#[test]
fn search_skips_the_mirror_and_disconnected_ring_points_in_order() {
    use crate::play::combat::CombatManager;
    use crate::tests::fake::with_context;

    let (mut units, buildings) = base(3);
    let mut army = spearmen(300, 3, (60, 60));
    army[2].x = 61;
    units.extend(army.clone());
    let mut world = FakeWorld::new(units, buildings);
    let config = Config::default();
    let mut board = Blackboard::default();
    // Learn the itinerary from the public questions. With no connection
    // there must be no route search or march, even to the mirrored base.
    world.disconnected = true;
    let search = |world: &FakeWorld, board: &mut Blackboard| {
        let (result, seat) = with_context(world, &[], board, &config, |ctx| {
            CombatManager::default().search(ctx, &army, (60, 60))
        });
        result.unwrap();
        seat.formation_moves()
    };
    assert!(search(&world, &mut board).is_empty());
    assert!(world.route_queries.borrow().is_empty());
    assert!(world.frontier_queries.borrow().is_empty());
    assert_eq!(board.search_index, 0);
    let points: Vec<_> = world
        .reachability_queries
        .borrow()
        .iter()
        .map(|&(_, to)| to)
        .collect();
    assert_eq!(points.len(), 9);
    assert_eq!(points[1], (220, 220));
    let (first, later) = (points[2], points[3]);
    // The third soldier is across a narrow channel in the very same cell.
    world.disconnected = false;
    world.route_fn = Some(Box::new(move |from, to| {
        (from != (61, 60) && [first, later, (60, 60)].contains(&to))
            .then(|| FakeWorld::straight(from, to))
    }));
    let moves = search(&world, &mut board);
    assert_eq!(board.search_index, 2);
    assert_eq!(board.march_goal, Some(first));
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].0, vec![300, 301]);
    assert!(moves[0].3);
    assert!(
        world
            .route_queries
            .borrow()
            .iter()
            .all(|&(_, to)| to == first)
    );
}

#[test]
fn search_waits_for_a_component_answer_and_reconsiders_after_the_view_changes() {
    use crate::play::combat::CombatManager;
    use crate::tests::fake::with_context;

    let (mut units, buildings) = base(3);
    let army = spearmen(300, 2, (60, 60));
    units.extend(army.clone());
    let mut world = FakeWorld::new(units, buildings);
    let mut board = Blackboard::default();
    let config = Config::default();
    let search = |world: &FakeWorld, board: &mut Blackboard, budget| {
        let (result, seat) = with_context(world, &[], board, &config, |ctx| {
            ctx.land_query_limit = budget;
            CombatManager::default().search(ctx, &army, (60, 60))
        });
        result.unwrap();
        seat.formation_moves()
    };
    assert!(search(&world, &mut board, 0).is_empty());
    assert_eq!(board.search_index, 0);
    assert!(world.reachability_queries.borrow().is_empty());
    world.known_fn = Some(Box::new(|at| at == (60, 60)));
    assert!(search(&world, &mut board, config.land_queries_per_decision).is_empty());
    assert!(world.route_queries.borrow().is_empty());
    world.known_fn = None;
    let moves = search(&world, &mut board, config.land_queries_per_decision);
    assert_eq!(moves.len(), 1);
    assert_eq!(board.search_index, 0);
    assert_eq!(
        board.march_goal,
        Some(world.reachability_queries.borrow()[0].1)
    );
}

#[test]
fn refused_mirror_skips_to_the_ring_but_a_counter_keeps_its_bearing() {
    use crate::play::combat::CombatManager;
    use crate::tests::fake::with_context;
    let (mut units, buildings) = base(3);
    let army = spearmen(300, 2, (60, 60));
    units.extend(army.clone());
    let home = buildings[0].center();
    let world = FakeWorld::new(units, buildings);
    let mut board = Blackboard::default();
    let config = Config::default();
    let search = |board: &mut Blackboard, budget| {
        let (result, seat) = with_context(&world, &[], board, &config, |ctx| {
            ctx.land_query_limit = budget;
            CombatManager::default().search(ctx, &army, (60, 60))
        });
        result.unwrap();
        seat.formation_moves()
    };
    board.bad_moves.insert((299 - home.0, 299 - home.1));
    assert_eq!(
        search(&mut board, config.land_queries_per_decision).len(),
        1
    );
    assert_eq!(board.march_goal, Some((220, 220)));
    assert_eq!(board.search_index, 1);

    board.counter_owner = Some(2);
    board.counter_until = world.tick as i64 + 100;
    board.counter_bearing = Some((1, 0));
    board.attacking = true;
    world.reachability_queries.borrow_mut().clear();
    assert!(search(&mut board, 0).is_empty());
    assert!(world.reachability_queries.borrow().is_empty());
    assert_eq!(board.counter_owner, Some(2));
    board.bad_moves.insert((296, home.1));
    assert!(search(&mut board, config.land_queries_per_decision).is_empty());
    assert_eq!(
        &*world.reachability_queries.borrow(),
        &[((60, 60), (296, home.1))]
    );
    assert!(board.attacking);
    assert_eq!(board.counter_owner, Some(2));
}
