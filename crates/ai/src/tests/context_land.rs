//! Land-query budget and caches, and the build-site budget (`ai/aoe_ai/context.py`).
use aoe_sdk::{Age, BuildingKind};

use super::fake::{FakeWorld, base, economy, with_context};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::view::Economy;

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
fn a_failed_route_is_remembered_for_the_retry_time_of_the_config() {
    let mut world = world();
    world.disconnected = true;
    let mut board = Blackboard::default();
    with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        ctx.land_route((10, 10), (20, 10))
    });
    // 10 seconds at 20 ticks a second after tick 100.
    assert_eq!(
        board.land_failures.get(&((10, 10), (20, 10))).copied(),
        Some(300)
    );
}

#[test]
fn a_found_route_is_asked_once_per_decision() {
    let world = world();
    let mut board = Blackboard::default();
    let (routes, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        (
            ctx.land_route((10, 10), (13, 10)),
            ctx.land_route((10, 10), (13, 10)),
        )
    });
    let path = Some(vec![(10, 10), (11, 10), (12, 10), (13, 10)]);
    assert_eq!(routes, (path.clone(), path));
    assert_eq!(world.route_queries.borrow().len(), 1);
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
fn a_frontier_query_spends_the_same_land_budget() {
    let world = world();
    let mut board = Blackboard::default();
    let config = Config {
        land_queries_per_decision: 1,
        ..Config::default()
    };
    let (seen, _) = with_context(&world, &[], &mut board, &config, |ctx| {
        let frontier = ctx.land_frontier((10, 10), (14, 10));
        (
            frontier,
            ctx.land_route((10, 10), (12, 10)),
            ctx.land_budget_exhausted(),
        )
    });
    assert_eq!(seen, (Some((14, 10)), None, true));
    assert_eq!(world.frontier_queries.borrow().len(), 1);
    assert!(world.route_queries.borrow().is_empty());
}

#[test]
fn in_a_late_economy_routes_between_unknown_tiles_are_not_even_asked() {
    let (units, buildings) = base(128);
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(Economy {
        age: Age::Castle,
        ..economy()
    });
    let mut board = Blackboard::default();
    let (seen, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        assert!(ctx.late_economy);
        (
            ctx.land_route((-5, -5), (10, 10)),
            ctx.land_frontier((-5, -5), (10, 10)),
        )
    });
    assert_eq!(seen, (None, None));
    assert!(world.route_queries.borrow().is_empty() && world.frontier_queries.borrow().is_empty());
}

#[test]
fn a_land_hop_follows_the_proven_route_up_to_the_hop_length() {
    let world = world();
    let mut board = Blackboard::default();
    let (hop, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        (
            ctx.land_hop((60, 60), (250, 250)),
            ctx.land_hop((60, 60), (65, 60)),
        )
    });
    // 33 diagonal steps are 46.7 tiles; the 34th would pass the 48 of `march_hop_tiles`.
    assert_eq!(hop, ((93, 93), (65, 60)));
}

#[test]
fn a_land_hop_without_a_route_stays_where_it_is() {
    let mut world = world();
    world.disconnected = true;
    let mut board = Blackboard::default();
    let (hop, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        ctx.land_hop((60, 60), (250, 250))
    });
    assert_eq!(hop, (60, 60));
}

#[test]
fn a_land_hop_avoids_a_destination_the_server_refused() {
    let world = world();
    let mut board = Blackboard::default();
    board.bad_moves.insert((93, 93));
    let (hop, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        ctx.land_hop((60, 60), (250, 250))
    });
    // Half of the 33 steps, on the way that is proven.
    assert_eq!(hop, (76, 76));
    board.bad_moves.insert(hop);
    let (hop, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        ctx.land_hop((60, 60), (250, 250))
    });
    assert_eq!(hop, (60, 60), "refused twice: no third try");
}

#[test]
fn build_site_searches_stop_at_the_per_decision_limit() {
    let world = world();
    let mut board = Blackboard::default();
    let (sites, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        (0..6)
            .map(|i| ctx.find_build_site(BuildingKind::LumberCamp, (80 + i, 50), 24, 1))
            .collect::<Vec<_>>()
    });
    assert_eq!(sites[0], Some((83, 53)));
    assert!(sites[..4].iter().all(Option::is_some));
    assert_eq!(&sites[4..], &[None, None]);
    assert_eq!(world.sites.borrow().len(), 4);
    assert_eq!(
        world.sites.borrow()[0],
        (BuildingKind::LumberCamp, (80, 50))
    );
}

#[test]
fn a_refused_build_site_is_never_offered_again_so_the_next_nearest_is() {
    let world = world();
    let mut board = Blackboard::default();
    board.bad_sites.insert(("House".to_owned(), 83, 53));
    board.bad_sites.insert(("Barracks".to_owned(), 84, 53));
    let (sites, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        (
            ctx.find_build_site(BuildingKind::House, (80, 50), 24, 1),
            ctx.find_build_site(BuildingKind::House, (80, 50), 24, 0),
        )
    });
    // The fake's nearest site is (83, 53): refused for a House, so the next.
    assert_eq!(sites.0, Some((84, 53)), "a refused House site is skipped");
    assert_eq!(sites.1, Some((84, 53)), "whatever the gap asked for");
    let (barracks, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        ctx.find_build_site(BuildingKind::Barracks, (80, 50), 24, 1)
    });
    assert_eq!(barracks, Some((83, 53)), "a refusal is per building kind");
}

#[test]
fn prefer_a_proven_build_site_and_keep_the_unproven_one_available() {
    let mut world = world();
    world.economy = Some(economy());
    // Every tile beside the nearest House site (83, 53) is walled off.
    world.route_fn = Some(Box::new(|from, to| {
        (to.0 > 85).then(|| FakeWorld::straight(from, to))
    }));
    let mut board = Blackboard::default();
    let (placed, seat) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        let builder = ctx.villagers[0].id;
        crate::play::constructor::place(ctx, BuildingKind::House, (80, 50), &[builder], None, 1)
    });
    assert_eq!(placed.ok(), Some(true));
    assert_eq!(
        seat.orders.iter().find_map(|o| match o {
            aoe_sdk::Order::Build { origin, .. } => Some((origin.x, origin.y)),
            _ => None,
        }),
        Some((84, 53)),
        "the next site, one a villager reaches"
    );
    assert!(board.bad_sites.is_empty(), "only a server refusal persists");
    assert!(world.route_queries.borrow().is_empty());
    assert!(!world.reachability_queries.borrow().is_empty());
}

#[test]
fn a_house_can_be_built_from_the_far_end_of_a_side() {
    let mut world = world();
    world.economy = Some(economy());
    let kind = BuildingKind::House;
    let approach = (83 + kind.side(), 53 + kind.depth() - 1);
    world.route_fn = Some(Box::new(move |from, to| {
        (to == approach).then(|| FakeWorld::straight(from, to))
    }));

    let mut board = Blackboard::default();
    let (placed, seat) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        let builder = ctx.villagers[0].id;
        crate::play::constructor::place(ctx, kind, (80, 50), &[builder], None, 1)
    });

    assert_eq!(placed.ok(), Some(true));
    assert!(seat.orders.iter().any(|order| matches!(order,
        aoe_sdk::Order::Build { origin, .. } if (origin.x, origin.y) == (83, 53)
    )));
    assert!(
        world
            .reachability_queries
            .borrow()
            .iter()
            .any(|&(_, to)| to == approach)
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
fn an_unseen_approach_is_left_to_the_authority_if_no_proven_site_exists() {
    let mut world = world();
    world.economy = Some(economy());
    world.disconnected = true;
    world.known_fn = Some(Box::new(|tile| tile != (85, 54)));

    let mut board = Blackboard::default();
    let (placed, seat) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        let builder = ctx.villagers[0].id;
        crate::play::constructor::place(ctx, BuildingKind::House, (80, 50), &[builder], None, 1)
    });

    assert_eq!(placed.ok(), Some(true));
    assert!(seat.orders.iter().any(|order| matches!(order,
        aoe_sdk::Order::Build { origin, .. } if (origin.x, origin.y) == (83, 53)
    )));
    assert!(
        board.bad_sites.is_empty(),
        "the SDK route is not an authoritative refusal"
    );
}

#[test]
fn failed_routes_on_observed_ground_defer_construction_without_blacklisting() {
    let mut world = world();
    world.economy = Some(economy());
    world.disconnected = true;

    let mut board = Blackboard::default();
    let config = Config::default();
    let (placed, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
        let builder = ctx.villagers[0].id;
        crate::play::constructor::place(ctx, BuildingKind::House, (80, 50), &[builder], None, 1)
    });

    assert_eq!(placed.ok(), Some(false));
    assert!(seat.orders.is_empty());
    assert!(board.bad_sites.is_empty());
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

#[test]
fn construction_search_widens_when_each_decision_has_one_site_query_left() {
    let mut world = world();
    world.site_fn = Some(Box::new(|_, near, reach, _| {
        (reach >= 36).then_some((near.0 + 25, near.1))
    }));
    let mut board = Blackboard::default();
    let config = Config::default();

    let built = [100, 110, 120, 130].into_iter().any(|tick| {
        world.tick = tick;
        let (placed, _) = with_context(&world, &[], &mut board, &config, |ctx| {
            for _ in 1..config.site_queries_per_decision {
                ctx.find_build_site(BuildingKind::Mill, (80, 50), 10, 0);
            }
            let builder = ctx.villagers[0].id;
            crate::play::constructor::place(ctx, BuildingKind::House, (80, 50), &[builder], None, 1)
        });
        placed.unwrap()
    });

    assert!(
        built,
        "a completed local search should widen on a later decision"
    );
}

#[test]
fn construction_search_resumes_an_approach_after_the_route_cache_expires() {
    let mut world = world();
    world.route_fn = Some(Box::new(|from, to| {
        (to == (85, 54)).then(|| FakeWorld::straight(from, to))
    }));
    let mut board = Blackboard::default();
    let config = Config {
        land_queries_per_decision: 1,
        land_retry_seconds: 1,
        ..Config::default()
    };

    let built = (1..=12).any(|decision| {
        world.tick = decision * u64::from(world.tick_hz);
        let (placed, _) = with_context(&world, &[], &mut board, &config, |ctx| {
            let builder = ctx.villagers[0].id;
            crate::play::constructor::place(ctx, BuildingKind::House, (80, 50), &[builder], None, 1)
        });
        placed.unwrap()
    });

    assert!(
        built,
        "the search should reach an approach beyond its first probe"
    );
}

#[test]
fn construction_search_advances_when_the_builder_moves_between_probes() {
    let mut world = world();
    world.route_fn = Some(Box::new(|from, to| {
        (to.0 == 89).then(|| FakeWorld::straight(from, to))
    }));
    let mut board = Blackboard::default();
    let config = Config {
        land_queries_per_decision: 1,
        ..Config::default()
    };

    let built = (0..12).any(|decision| {
        world.tick = 100 + decision * 10;
        world.units[0].x = 200 + decision as i32;
        let (placed, _) = with_context(&world, &[], &mut board, &config, |ctx| {
            let builder = ctx.villagers[0].id;
            crate::play::constructor::place(ctx, BuildingKind::House, (80, 50), &[builder], None, 1)
        });
        placed.unwrap()
    });

    assert!(built, "a moving builder should still consider later sites");
}

#[test]
fn whether_a_tile_is_known_is_asked_once_per_decision() {
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = asked.clone();
    let mut world = world();
    world.known_fn = Some(Box::new(move |tile| {
        count.set(count.get() + 1);
        tile.0 < 20
    }));
    let mut board = Blackboard::default();
    for decisions in 1..=2 {
        let before = asked.get();
        with_context(&world, &[], &mut board, &Config::default(), |ctx| {
            let start = asked.get();
            for _ in 0..500 {
                assert!(ctx.knows_land((10, 10)));
                assert!(!ctx.knows_land((30, 10)));
            }
            assert_eq!(asked.get() - start, 2);
        });
        assert!(asked.get() > before, "decision {decisions} asks again");
    }
}
