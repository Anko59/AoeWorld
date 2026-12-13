//! A march goes to a far target hop by hop: the route found for the first hop
//! serves the later ones (`Context::march_route`).
use super::super::fake::{FakeWorld, base, with_context};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::view::Tile;

const HOME: Tile = (10, 10);
const FAR: Tile = (250, 10);

fn world() -> FakeWorld {
    let (units, buildings) = base(3);
    FakeWorld::new(units, buildings)
}

/// One decision's hop from `origin` toward `goal`, with what the seat remembers.
fn hop(world: &mut FakeWorld, board: &mut Blackboard, origin: Tile, goal: Tile) -> Tile {
    world.tick += 10;
    with_context(world, &[], board, &Config::default(), |ctx| {
        ctx.land_hop(origin, goal)
    })
    .0
}

/// The hop a seat that remembers nothing takes: a search of the whole way.
fn fresh_hop(origin: Tile, goal: Tile) -> Tile {
    hop(&mut world(), &mut Blackboard::default(), origin, goal)
}

#[test]
fn later_hops_follow_the_first_route_and_search_nothing() {
    let mut world = world();
    let mut board = Blackboard::default();
    let mut at = HOME;
    let mut hops = 0;
    while at != FAR {
        let next = hop(&mut world, &mut board, at, FAR);
        // Standing on the route, the rest of it is the route a search finds.
        assert_eq!(next, fresh_hop(at, FAR), "hop {hops} from {at:?}");
        assert_ne!(next, at);
        at = next;
        hops += 1;
    }
    assert_eq!(hops, 5);
    assert_eq!(*world.route_queries.borrow(), [(HOME, FAR)]);
    assert_eq!(board.stats.get("march_routes_continued"), Some(&4));
}

#[test]
fn a_group_beside_the_route_searches_only_the_link_onto_it() {
    let mut world = world();
    let mut board = Blackboard::default();
    let first = hop(&mut world, &mut board, HOME, FAR);
    assert_eq!(first, (58, 10));
    // The formation stopped around the hop: its middle is three tiles off.
    let beside = (first.0 + 1, first.1 + 3);
    let second = hop(&mut world, &mut board, beside, FAR);
    let queries = world.route_queries.borrow().clone();
    assert_eq!(queries.len(), 2);
    let (from, onto) = queries[1];
    assert_eq!(from, beside);
    assert_ne!(onto, FAR, "the far target is not searched again");
    assert!((onto.0 - beside.0).abs().max((onto.1 - beside.1).abs()) <= 3);
    // The hop lies on the proven route, as far ahead as a hop goes.
    assert_eq!(second.1, 10);
    assert!((44..=48).contains(&(second.0 - beside.0)), "{second:?}");
}

#[test]
fn a_group_far_from_every_route_or_bound_elsewhere_searches_the_whole_way() {
    let mut world = world();
    let mut board = Blackboard::default();
    hop(&mut world, &mut board, HOME, FAR);
    let join = Config::default().march_route_join_tiles;
    let away = (HOME.0 + 20, HOME.1 + join + 1);
    assert_eq!(hop(&mut world, &mut board, away, FAR), fresh_hop(away, FAR));
    let other = (250, 200);
    assert_eq!(
        hop(&mut world, &mut board, HOME, other),
        fresh_hop(HOME, other)
    );
    assert_eq!(
        *world.route_queries.borrow(),
        [(HOME, FAR), (away, FAR), (HOME, other)]
    );
    assert_eq!(board.march_routes.len(), 3);
}

#[test]
fn newly_known_land_forgets_the_routes_proven_before_it() {
    let mut world = world();
    let mut board = Blackboard::default();
    let first = hop(&mut world, &mut board, HOME, FAR);
    world.land_revision += 1;
    hop(&mut world, &mut board, first, FAR);
    assert_eq!(*world.route_queries.borrow(), [(HOME, FAR), (first, FAR)]);
    assert_eq!(board.march_routes.len(), 1);
}

#[test]
fn a_link_that_cannot_be_proven_falls_back_to_the_whole_search() {
    let mut world = world();
    let mut board = Blackboard::default();
    let first = hop(&mut world, &mut board, HOME, FAR);
    // A cliff between the group and the route: only the way to the far
    // target itself is known to connect.
    world.route_fn = Some(Box::new(|from, to| {
        (to == FAR).then(|| FakeWorld::straight(from, to))
    }));
    let beside = (first.0, first.1 + 4);
    assert_eq!(
        hop(&mut world, &mut board, beside, FAR),
        fresh_hop(beside, FAR)
    );
    let queries = world.route_queries.borrow().clone();
    assert_eq!(queries.len(), 3);
    assert_eq!(queries[2], (beside, FAR));
}

#[test]
fn a_link_that_winds_around_an_obstacle_is_no_shortcut_onto_the_route() {
    let mut world = world();
    let mut board = Blackboard::default();
    let first = hop(&mut world, &mut board, HOME, FAR);
    // A river between the group and the route: the way onto the route goes
    // twenty tiles down the bank and back, the way to the target does not.
    world.route_fn = Some(Box::new(|from, to| {
        if to == FAR {
            return Some(FakeWorld::straight(from, to));
        }
        let ford = (from.0, from.1 + 20);
        let mut around = FakeWorld::straight(from, ford);
        around.extend(FakeWorld::straight(ford, to).into_iter().skip(1));
        Some(around)
    }));
    let beside = (first.0, first.1 + 4);
    assert_eq!(
        hop(&mut world, &mut board, beside, FAR),
        fresh_hop(beside, FAR)
    );
    assert_eq!(world.route_queries.borrow().len(), 3);
    assert_eq!(board.stats.get("march_routes_continued"), None);
}

#[test]
fn the_seat_remembers_a_bounded_number_of_routes_and_keeps_the_used_ones() {
    let mut world = world();
    let mut board = Blackboard::default();
    let memory = Config::default().march_route_memory;
    let goal = |i: usize| (250, 20 + 10 * i as i32);
    for i in 0..memory {
        hop(&mut world, &mut board, HOME, goal(i));
    }
    // The oldest route is used again, then one more goal arrives.
    let along = (HOME.0 + 30, 10 + (goal(0).1 - 10).min(30));
    hop(&mut world, &mut board, along, goal(0));
    hop(&mut world, &mut board, HOME, goal(memory));
    assert_eq!(board.march_routes.len(), memory);
    let goals: Vec<Tile> = board.march_routes.iter().map(|(goal, _)| *goal).collect();
    assert!(goals.contains(&goal(0)), "the route in use is kept");
    assert!(
        !goals.contains(&goal(1)),
        "the one unused longest is dropped"
    );
    assert_eq!(goals.last(), Some(&goal(memory)));
}
