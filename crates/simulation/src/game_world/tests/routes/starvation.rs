//! The owner's frozen match (100 players, 11,000 units): 669 of the human's
//! 874 "Moving" units did not move in five minutes. Two near searches held
//! their player's near slots for hours: orders into sealed ground flooding a
//! continent, restarted from nothing by every building placed on the flood.
//! Everyone behind them was refused a slot, and the fair share was divided by
//! all waiting units (847 of them), so the holders got 1 or 2 work a tick
//! while the rest of the share went unused. Every waiting unit must now get
//! an answer, a route or a failure that ends its order, in bounded time.
use super::fairness::tile_position;
use super::*;

use crate::game_world::route_scheduler::NEAR_ROUTE_ANSWER_TICKS as NEAR_ANSWER_TICKS;

const CX: i32 = 500;
const CY: i32 = 500;
/// Radius of sealed ground too large for the sealed-destination proof, whose
/// centre is still a near route (at most 64 tiles) from just outside it.
const RADIUS: i32 = 40;

fn sealed_near_world() -> GameWorld {
    let config = WorldConfig::new(1_024, 1_024, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    for dx in -RADIUS..=RADIUS {
        for dy in -RADIUS..=RADIUS {
            if dx.abs() == RADIUS || dy.abs() == RADIUS {
                world
                    .economy
                    .blocked_tiles
                    .insert(TileCoord::new(CX + dx, CY + dy));
            }
        }
    }
    // A wall 140 long: going around it costs more than the fast attempt, so
    // each order needs a search slot, yet it has an ordinary near route.
    for x in 130..270 {
        world.economy.blocked_tiles.insert(TileCoord::new(x, 200));
    }
    world
}

/// Orders into the sealed ground that no fast attempt can settle. A contact
/// order the region layer proves disconnected is refused when issued (#978).
fn hopeless_orders(world: &mut GameWorld, player: PlayerId) -> Vec<EntityId> {
    let out = RADIUS + 1;
    [(0, -out), (0, out)]
        .into_iter()
        .map(|(dx, dy)| {
            let id = world
                .spawn_unit(player, tile_position(CX + dx, CY + dy))
                .expect("unit");
            assert_eq!(
                world.issue_task_move(id, tile_position(CX, CY)),
                Err(GameWorldError::Unreachable)
            );
            id
        })
        .collect()
}

/// Orders across the wall, spaced so that no two share a route's start.
fn detour_orders(world: &mut GameWorld, player: PlayerId, count: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            let x = 180 + (n % 20) * 2;
            let y = 190 - (n / 20) * 2;
            let id = world.spawn_unit(player, tile_position(x, y)).expect("unit");
            assert_eq!(world.issue_move(id, tile_position(x, 210)), Ok(true));
            id
        })
        .collect()
}

fn answered(world: &GameWorld, id: EntityId) -> bool {
    let unit = world.unit(id).expect("unit");
    world.movement_order(id).is_none() || !unit.planning
}

#[test]
fn hopeless_near_searches_do_not_starve_the_routes_of_their_player() {
    let mut world = sealed_near_world();
    let player = PlayerId(3);
    let hopeless = hopeless_orders(&mut world, player);
    for _ in 0..10 {
        world.advance();
    }
    assert_eq!(
        world.route_scheduler_stats().searches,
        0,
        "sealed searches are proved without holding slots"
    );
    let detours = detour_orders(&mut world, player, 60);
    let mut served = std::collections::BTreeSet::new();
    let mut oldest = 0;
    for _ in 0..NEAR_ANSWER_TICKS + 5 {
        world.advance();
        oldest = oldest.max(world.route_scheduler_stats().oldest_wait_ticks);
        for &id in &detours {
            if answered(&world, id) && served.insert(id) {
                assert_eq!(world.movement_failure(id), None, "route answer for {id:?}");
                // This checks route service. Stop answered units before
                // their many overlapping detours meet at the wall's ends.
                world.issue_stop(player, id).expect("stop served unit");
            }
        }
    }
    let stats = world.route_scheduler_stats();
    let unanswered = detours.iter().filter(|id| !answered(&world, **id)).count();
    assert_eq!(
        unanswered, 0,
        "units behind the hopeless searches: {stats:?}"
    );
    assert_eq!(served.len(), detours.len(), "{stats:?}");
    assert!(oldest <= NEAR_ANSWER_TICKS, "waited {oldest}: {stats:?}");
    for id in hopeless {
        let unit = world.unit(id).expect("unit");
        assert!(world.movement_order(id).is_none(), "{stats:?}");
        assert_eq!(unit.task, crate::UnitTask::Idle);
        assert!(!unit.planning && !unit.moving);
    }
    assert_eq!(world.route_scheduler_stats().searches, 0);
}

/// The match's pattern: the oldest waiter's work fell from 1.1 million back
/// to 1,037 and rose again, over and over, because every change to the ground
/// it had searched restarted it. Restarts must not extend its answer.
#[test]
fn a_search_restarted_by_ground_changes_still_answers_in_bounded_time() {
    let mut world = sealed_near_world();
    world.fast_route_budget = Some(0);
    let hopeless = hopeless_orders(&mut world, PlayerId(3));
    let area = aoe_core::TileRect::new(
        TileCoord::new(CX, CY - RADIUS - 2),
        TileCoord::new(CX + 1, CY - RADIUS - 1),
    );
    for _ in 0..10 {
        world.collision_closed(area);
        world.planning_budget = Some(1);
        world.fast_route_budget = Some(0);
        world.advance();
        assert!(
            hopeless
                .iter()
                .all(|&id| world.movement_order(id).is_none()),
            "region proof must not wait for a search budget"
        );
    }
    for id in hopeless {
        assert!(world.movement_order(id).is_none());
        assert_eq!(world.unit(id).expect("unit").task, crate::UnitTask::Idle);
    }
}

/// Sealed targets project to a reachable layout and settle, without a deadline.
#[test]
fn a_near_group_stops_at_its_frontier_without_waiting_for_an_expiry() {
    frontier_group_settles(RADIUS + 3, 600);
}

#[test]
fn a_far_group_stops_at_its_frontier_without_wait_renewals() {
    frontier_group_settles(RADIUS + 100, 3_000);
}

fn frontier_group_settles(distance: i32, ticks: usize) {
    let mut world = sealed_near_world();
    let units = (0..6)
        .map(|n| {
            world
                .spawn_unit(PlayerId(3), tile_position(CX - 3 + n, CY - distance))
                .unwrap()
        })
        .collect::<Vec<_>>();
    world
        .issue_formation_move(
            PlayerId(3),
            &units,
            aoe_core::Formation::Line,
            tile_position(CX, CY),
            false,
            false,
        )
        .unwrap();
    for _ in 0..ticks {
        world.advance();
    }
    assert_eq!(world.route_metrics.attribution.group_orders_expired, 0);
    assert_eq!(world.route_metrics.attribution.group_wait_renewals, 0);
    assert_eq!(world.route_metrics.attribution.group_stopped_short, 1);
    for id in units {
        let unit = world.unit(id).unwrap();
        assert!(
            !unit.moving && !unit.planning,
            "{id:?} still pressing: {unit:?}"
        );
        assert!(
            unit.position.tile_floor().y < CY - RADIUS,
            "outside the sealed ring"
        );
    }
}

#[test]
fn route_failure_issuer_counts_an_issue_time_refusal_once() {
    let mut world = sealed_near_world();
    let id = world
        .spawn_unit(PlayerId(3), tile_position(CX, CY - RADIUS - 1))
        .unwrap();
    assert_eq!(
        world.with_order_issuer(crate::OrderIssuer::Steward, |w| {
            w.issue_task_move(id, tile_position(CX, CY))
        }),
        Err(GameWorldError::Unreachable)
    );
    assert_eq!(
        world.order_route_failures().map(|(_, count)| count),
        [0, 0, 0, 1, 0, 0, 0, 0, 0]
    );
}

#[test]
fn route_failure_issuer_counts_a_queued_region_proof_once() {
    use crate::OrderIssuer;

    let mut world = sealed_near_world();
    let id = world
        .spawn_unit(PlayerId(3), tile_position(CX, CY - RADIUS - 1))
        .unwrap();
    world.fast_route_budget = Some(0);
    world.planning_budget = Some(0);
    assert_eq!(
        world.with_order_issuer(OrderIssuer::PythonAi, |w| {
            w.issue_move(id, tile_position(CX, CY))
        }),
        Ok(true)
    );
    assert!(world.waiting_for_route(world.lookup[&id]));
    world.with_order_issuer(OrderIssuer::General, |w| w.advance());
    assert_eq!(
        world.movement_failure(id),
        Some(GameWorldError::Unreachable)
    );
    assert_eq!(
        world.order_route_failures().map(|(_, count)| count),
        [0, 1, 0, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn every_failed_search_counts_its_work_by_reason_for_its_caller() {
    let mut attribution = crate::RouteAttribution::default();
    let at = Some(std::panic::Location::caller());
    let (from, to) = (TileCoord::new(0, 0), TileCoord::new(10, 0));
    // A search limit of any size, and an unreachable goal inside 1 to 4 Ki.
    attribution.failed(UnitKind::Villager, from, to, 50_000, 2, at, None);
    attribution.failed(UnitKind::Villager, from, to, 2_000, 0, at, None);
    let caller = attribution.callers.values().next().unwrap();
    assert_eq!(caller.failed_work_by_reason, [2_000, 0, 50_000, 0, 0]);
}

/// A contact order into sealed ground from beyond the near range is refused
/// when issued, as a near one is: no search floods the region to find out.
#[test]
fn a_far_contact_order_into_sealed_ground_is_refused_when_issued() {
    let mut world = sealed_near_world();
    let id = world
        .spawn_unit(PlayerId(3), tile_position(CX - 100, CY))
        .unwrap();
    assert_eq!(
        world.issue_task_move(id, tile_position(CX, CY)),
        Err(GameWorldError::Unreachable)
    );
}

#[test]
fn a_costly_failed_search_is_sampled_with_its_goal() {
    let mut attribution = crate::RouteAttribution::default();
    let at = Some(std::panic::Location::caller());
    let (from, to) = (TileCoord::new(3, 4), TileCoord::new(30, 40));
    attribution.failed(UnitKind::Villager, from, to, 2_000, 0, at, None);
    assert!(attribution.large_samples.is_empty());
    attribution.failed(UnitKind::Villager, from, to, 50_000, 0, at, None);
    let sample = attribution.large_samples.back().unwrap();
    assert!(
        sample.ends_with("Villager (3,4)->(30,40) unreachable work 50000"),
        "{sample}"
    );
}

#[test]
fn route_refusal_is_shared_by_the_region_pair_until_terrain_changes() {
    let mut world = sealed_near_world();
    let player = PlayerId(3);
    let issue = |world: &mut GameWorld, x, goal_x| {
        let id = world
            .spawn_unit(player, tile_position(x, CY - RADIUS - 1))
            .unwrap();
        world.issue_task_move(id, tile_position(goal_x, CY))
    };
    assert_eq!(issue(&mut world, CX, CX), Err(GameWorldError::Unreachable));
    let first = world.region_stats();
    assert!(first.searched > 0);
    assert_eq!(first.frontier_cells, 0);
    for offset in 1..5 {
        assert_eq!(
            issue(&mut world, CX + offset, CX + offset),
            Err(GameWorldError::Unreachable)
        );
    }
    assert_eq!(world.region_stats().searched, first.searched);
    assert_eq!(world.region_stats().frontier_cells, first.frontier_cells);
    assert_eq!(world.route_metrics.searches_started, 0);

    // An edit far from everything the proof read keeps it (#1524 W4 item 1).
    let isolated = TileCoord::new(15, 15);
    world.economy.blocked_tiles.insert(isolated);
    world.collision_closed(aoe_core::TileRect::from_xywh(15, 15, 1, 1));
    assert_eq!(
        issue(&mut world, CX + 5, CX + 5),
        Err(GameWorldError::Unreachable)
    );
    assert_eq!(world.region_stats().searched, first.searched);
    assert!(world.region_stats().refusal_survived + world.region_stats().proof_survived > 0);

    let entrance = TileCoord::new(CX + 6, CY - RADIUS);
    world.economy.blocked_tiles.remove(&entrance);
    world.collision_opened(aoe_core::TileRect::from_xywh(entrance.x, entrance.y, 1, 1));
    assert_eq!(issue(&mut world, CX + 6, CX + 6), Ok(true));
}

#[test]
fn a_refused_area_order_is_shared_with_another_unit_in_the_same_region() {
    let mut world = sealed_near_world();
    let player = PlayerId(3);
    let id = world
        .spawn_unit(player, tile_position(CX, CY - RADIUS - 1))
        .unwrap();
    world.fast_route_budget = Some(0);
    world.planning_budget = Some(0);
    assert_eq!(world.issue_move(id, tile_position(CX, CY)), Ok(true));
    world.advance();
    assert_eq!(
        world.movement_failure(id),
        Some(GameWorldError::Unreachable)
    );
    let area_retry = world
        .spawn_unit(player, tile_position(CX + 1, CY - RADIUS - 1))
        .unwrap();
    let searched = world.region_stats().searched;
    let work = world.route_metrics.issue_work;
    assert_eq!(
        world.issue_move(area_retry, tile_position(CX + 1, CY)),
        Err(GameWorldError::Unreachable)
    );
    assert_eq!(world.region_stats().searched, searched);
    assert_eq!(world.route_metrics.issue_work, work);

    let entrance = TileCoord::new(CX + 1, CY - RADIUS);
    world.economy.blocked_tiles.remove(&entrance);
    world.collision_opened(aoe_core::TileRect::from_xywh(entrance.x, entrance.y, 1, 1));
    assert_eq!(
        world.issue_move(area_retry, tile_position(CX + 1, CY)),
        Ok(true)
    );
}

#[test]
fn repeated_unreachable_moves_do_one_tile_search() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(0)).unwrap()).unwrap();
    for y in 109..=129 {
        for x in 109..=129 {
            if [109, 129].contains(&x) || [109, 129].contains(&y) {
                world.economy.blocked_tiles.insert(TileCoord::new(x, y));
            }
        }
    }
    let player = PlayerId(3);
    for y in 117..=121 {
        let unit = world.spawn_unit(player, tile_position(108, y)).unwrap();
        assert_eq!(
            world.issue_move(unit, tile_position(119, y)),
            Err(GameWorldError::Unreachable)
        );
        assert_eq!(world.route_metrics.searches_started, 1);
    }
}

/// The case `MAX_GROUP_ROUTE_RENEWALS` serves: a long way round to a near goal,
/// and ground inside the search that changes on every tick for longer than a
/// near wait. Each change restarts the search before its first leg.
#[test]
fn a_near_group_whose_search_is_restarted_every_tick_still_arrives() {
    let config = WorldConfig::new(1_024, 1_024, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    // Rows across the whole map with one gap each, left and right in turn.
    for (n, y) in (CY - RADIUS..CY).step_by(5).enumerate() {
        let gap = if n % 2 == 0 { CX - 60 } else { CX + 60 };
        for x in (0..1_024).filter(|x| !(gap..=gap + 3).contains(x)) {
            world.economy.blocked_tiles.insert(TileCoord::new(x, y));
        }
    }
    let start = TileCoord::new(CX - 3, CY - RADIUS - 3);
    let units = (0..6)
        .map(|n| {
            world
                .spawn_unit(PlayerId(3), tile_position(start.x + n, start.y))
                .unwrap()
        })
        .collect::<Vec<_>>();
    world
        .issue_formation_move(
            PlayerId(3),
            &units,
            aoe_core::Formation::Line,
            tile_position(CX, CY),
            false,
            false,
        )
        .unwrap();
    let changed = aoe_core::TileRect::from_xywh(start.x - 4, start.y - 2, 8, 1);
    for _ in 0..NEAR_ANSWER_TICKS + 300 {
        world.collision_closed(changed);
        world.advance();
    }
    assert_eq!(world.route_metrics.attribution.group_wait_renewals, 1);
    for _ in 0..12_000 {
        world.advance();
        if units.iter().all(|&id| !world.unit(id).unwrap().moving) {
            break;
        }
    }
    assert_eq!(world.route_metrics.expired, 0);
    for id in units {
        let at = world.unit(id).unwrap().position.tile_floor();
        let away = (at.x - CX).abs().max((at.y - CY).abs());
        assert!(away <= 8, "{id:?} stands at {at:?}");
    }
}
