//! A unit nobody watches sleeps between its steps. Its search is worked on
//! every tick all the same: it used to get one slice per step, so a route a
//! watched unit had in seconds took an unwatched one fourteen times as long.
use super::fairness::tile_position;
use super::*;

/// The ticks from an order across a wall 900 tiles long to its route.
fn wait_for_route(watched: bool) -> u64 {
    let config = WorldConfig::new(1_024, 1_024, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    for x in 62..962 {
        world.economy.blocked_tiles.insert(TileCoord::new(x, 500));
    }
    let (walker, person) = (PlayerId(3), PlayerId(9));
    world.set_human_seats(&[person]);
    if watched {
        world.set_human_views(&[crate::HumanView {
            player: person,
            region: aoe_core::TileRect::from_xywh(0, 0, 1_024, 1_024),
            unit_zoom: true,
        }]);
    }
    let id = world
        .spawn_unit(walker, tile_position(512, 480))
        .expect("unit");
    assert_eq!(world.issue_move(id, tile_position(512, 520)), Ok(true));
    // A unit on the first piece of its route plans on; it does not wait.
    let waits = |world: &GameWorld| world.waiting_for_route(world.lookup[&id]);
    let mut longest = 0;
    for tick in 0..5_000 {
        if !waits(&world) && tick > 0 {
            assert_eq!(world.movement_failure(id), None);
            return longest;
        }
        // A busy tick: a slice of the work this route needs.
        world.planning_budget = Some(super::fairness::FAIR_ROUTE_WORK_RESERVE);
        world.advance();
        longest = tick;
        if waits(&world) {
            let stats = world.route_scheduler_stats();
            assert_eq!(stats.waiting_units, 1, "the report sees it wait");
        }
    }
    panic!("no route");
}

#[test]
fn a_search_goes_on_while_its_unit_sleeps() {
    let (seen, unseen) = (wait_for_route(true), wait_for_route(false));
    assert!(seen > 2, "the route takes more than one slice: {seen}");
    assert!(unseen <= seen + 1, "{unseen} ticks against {seen}");
}

#[test]
fn a_new_search_issued_during_movement_is_still_in_the_queue_next_tick() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(0)).unwrap()).unwrap();
    let person = PlayerId(1);
    w.set_human_seats(&[person]);
    let from = tile_position(40, 40);
    let goal = tile_position(56, 40);
    let id = w.spawn_villager(PlayerId(0), from).unwrap();
    assert_eq!(w.issue_trip_move(id, goal), Ok(true));
    assert!(w.economy.commuting.contains_key(&id));

    // A view interrupts a booked walk. An obstacle on the line calls for
    // real navigation. Make its issue-time attempt defer for one tick.
    w.economy.blocked_tiles.insert(TileCoord::new(48, 40));
    w.set_human_views(&[crate::HumanView {
        player: person,
        region: aoe_core::TileRect::from_xywh(30, 30, 40, 40),
        unit_zoom: true,
    }]);
    w.fast_route_budget = Some(0);
    w.advance();
    assert!(!w.economy.commuting.contains_key(&id));
    assert!(w.waiting_for_route(w.lookup[&id]));
    assert_eq!(w.state_census().waiting, 1);
    assert_eq!(w.route_scheduler_stats().waiting_units, 1);
    assert!(w.wake_oracle().is_empty());
    w.advance();
    assert_eq!(w.state_census().waiting, 0);
    assert_eq!(w.movement_failure(id), None);
    assert_eq!(w.movement_goal(id), Some(goal));
    assert_ne!(w.unit(id).unwrap().position, from);
}
