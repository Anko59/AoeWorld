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
    let mut longest = 0;
    for tick in 0..5_000 {
        let waiting = world.unit(id).expect("unit").planning;
        if !waiting && tick > 0 {
            assert_eq!(world.movement_failure(id), None);
            return longest;
        }
        world.advance();
        longest = tick;
        if world.unit(id).expect("unit").planning {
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
