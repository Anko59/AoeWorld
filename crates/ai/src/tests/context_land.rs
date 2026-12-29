//! Land-query budget and caches, and the build-site budget (`ai/aoe_ai/context.py`).
use aoe_sdk::BuildingKind;

use super::fake::{FakeWorld, base, economy, with_context};
use crate::blackboard::Blackboard;
use crate::config::Config;

fn world() -> FakeWorld {
    let (units, buildings) = base(3);
    FakeWorld::new(units, buildings)
}

#[test]
fn disconnected_land_queries_are_bounded_and_retried_after_the_cooldown() {
    let mut world = world();
    world.disconnected = true;
    let mut board = Blackboard::default();
    let config = Config::default();
    for tick in [100, 120, 200] {
        world.tick = tick;
        let (route, _) = with_context(&world, &[], &mut board, &config, |ctx| {
            ctx.land_route((10, 10), (20, 10))
        });
        assert_eq!(route, None);
    }
    assert_eq!(world.route_queries.borrow().len(), 1);
    world.tick = 301;
    let (route, _) = with_context(&world, &[], &mut board, &config, |ctx| {
        ctx.land_route((10, 10), (20, 10))
    });
    assert_eq!(route, None);
    assert_eq!(world.route_queries.borrow().len(), 2);
    assert!(board.land_failures.len() <= config.land_cache_entries);
}

#[test]
fn newly_known_terrain_retries_a_failed_route_before_its_cooldown() {
    let mut world = world();
    world.disconnected = true;
    let mut board = Blackboard::default();
    let config = Config::default();
    let from = (10, 10);
    let to = (13, 10);
    let (before, _) = with_context(&world, &[], &mut board, &config, |ctx| {
        ctx.land_hop(from, to)
    });
    assert_eq!(before, from);

    world.tick += 1;
    world.land_revision += 1;
    world.disconnected = false;
    let (after, _) = with_context(&world, &[], &mut board, &config, |ctx| {
        ctx.land_hop(from, to)
    });
    assert_eq!(after, to);
}

#[test]
fn the_land_query_budget_leaves_later_routes_unanswered_not_failed() {
    let world = world();
    let mut board = Blackboard::default();
    let config = Config {
        land_queries_per_decision: 2,
        ..Config::default()
    };
    let (seen, _) = with_context(&world, &[], &mut board, &config, |ctx| {
        let first = ctx.land_route((10, 10), (12, 10));
        let second = ctx.land_route((10, 10), (14, 10));
        let third = ctx.land_route((10, 10), (16, 10));
        (
            first.is_some(),
            second.is_some(),
            third,
            ctx.land_unanswered((10, 10), (16, 10)),
            ctx.land_unanswered((10, 10), (12, 10)),
        )
    });
    assert_eq!(seen, (true, true, None, true, false));
    assert_eq!(world.route_queries.borrow().len(), 2);
    assert!(
        board.land_failures.is_empty(),
        "an unasked route is not a failure"
    );
}

#[test]
fn a_crew_can_build_when_its_second_worker_reaches_the_site() {
    let mut world = world();
    world.economy = Some(economy());
    let from = world.units[1].tile();
    world.route_fn = Some(Box::new(move |origin, to| {
        (origin == from).then(|| FakeWorld::straight(origin, to))
    }));

    let mut board = Blackboard::default();
    let (placed, seat) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        let builders = [ctx.villagers[0].id, ctx.villagers[1].id];
        crate::play::constructor::place(ctx, BuildingKind::House, (80, 50), &builders, None, 1)
    });

    assert_eq!(placed.ok(), Some(true));
    assert!(seat.orders.iter().any(|order| matches!(order,
        aoe_sdk::Order::Build { origin, builders, .. }
            if (origin.x, origin.y) == (83, 53) && builders.len() == 2
    )));
}

#[test]
fn construction_search_resumes_past_four_unreachable_sites() {
    let mut world = world();
    world.route_fn = Some(Box::new(|from, to| {
        (to.0 == 89).then(|| FakeWorld::straight(from, to))
    }));
    let mut board = Blackboard::default();
    let config = Config::default();

    let mut built = None;
    for tick in [100, 110, 120, 130, 140] {
        world.tick = tick;
        let (placed, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
            let builder = ctx.villagers[0].id;
            crate::play::constructor::place(ctx, BuildingKind::House, (80, 50), &[builder], None, 1)
        });
        if placed.unwrap() {
            built = seat.orders.iter().find_map(|order| match order {
                aoe_sdk::Order::Build { origin, .. } => Some((origin.x, origin.y)),
                _ => None,
            });
            break;
        }
    }

    assert_eq!(built, Some((87, 53)), "the fifth site has a reachable edge");
    assert!(board.bad_sites.is_empty(), "none was refused by the server");
}
