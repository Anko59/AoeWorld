//! The owner's long-game freeze: after about half an hour most of a player's
//! units stopped taking orders while a few still moved. A live 100-player
//! match showed units waiting for a route for the whole match, their search
//! restarted from nothing by every refused order (the AI re-sends refused
//! moves), so a search sealed off from its target never reached the
//! hopeless bound and held one of its player's two search slots forever.
use super::fairness::{FAIR_ROUTE_WORK_RESERVE, beside_ring, sealed_ring_world, tile_position};
use super::*;

/// Sends `id` into the sealed ring at `(cx, cy)`: a search with no route.
fn send_into_ring(world: &mut GameWorld, id: EntityId, cx: i32, cy: i32) {
    world.planning_budget = Some(FAIR_ROUTE_WORK_RESERVE);
    assert!(
        world
            .issue_move(id, tile_position(cx, cy))
            .expect("accepted")
    );
}

/// An order the world refuses after planning: its outcome is cached as
/// unreachable from where the unit stands.
fn refused_order(world: &mut GameWorld, id: EntityId, to: TileCoord) -> GameWorldError {
    let origin = world.unit(id).expect("unit").position.tile_floor();
    world.navigation_cache.insert(
        (false, world.unit(id).unwrap().player),
        origin,
        to,
        0,
        unchanged_area(),
        aoe_map::MovementOutcome::Unreachable,
    );
    let destination = WorldPosition::from_tile_center(to).expect("tile");
    world.issue_move(id, destination).expect_err("refused")
}

/// Ground no test changes, as the explored area of a planted cache entry.
fn unchanged_area() -> aoe_core::TileRect {
    aoe_core::TileRect::new(TileCoord::new(0, 0), TileCoord::new(1, 1))
}

#[test]
fn a_refused_order_keeps_the_route_search_already_spent() {
    let mut world = sealed_ring_world(512, 250, 250);
    let id = world
        .spawn_unit(PlayerId(1), beside_ring(250, 250, 0))
        .expect("unit");
    send_into_ring(&mut world, id, 250, 250);
    // One tick retains its search instead of restarting a refused order.
    world.advance();
    let work = world.units[world.lookup[&id]]
        .planner
        .as_deref()
        .expect("searching")
        .work();
    assert!(work > 0);
    let order = world.movement_order(id);

    let error = refused_order(&mut world, id, TileCoord::new(20, 20));

    assert_eq!(error, GameWorldError::Unreachable);
    let unit = &world.units[world.lookup[&id]];
    assert_eq!(unit.planner.as_deref().map(|p| p.work()), Some(work));
    assert_eq!(world.movement_order(id), order);
    assert_eq!(world.route_slots[&PlayerId(1)].searches, 1);
    assert_eq!(world.route_accounting_error(), None);
}

/// Two explorers sent into sealed-off ground, re-ordered every second with
/// orders the world refuses, as the AI does: before the fix their searches
/// restarted forever, held both of the player's search slots, and every
/// later order of that player waited for good.
#[test]
fn refused_orders_to_sealed_off_explorers_never_freeze_a_players_army() {
    let mut world = sealed_ring_world(1_024, 500, 500);
    let player = PlayerId(1);
    let explorers = (0..2)
        .map(|raw| {
            let id = world
                .spawn_unit(player, beside_ring(500, 500, raw))
                .expect("explorer");
            send_into_ring(&mut world, id, 500, 500);
            id
        })
        .collect::<Vec<_>>();
    let army = (0..20)
        .map(|n| {
            world
                .spawn_unit(player, tile_position(100 + n, 100))
                .expect("soldier")
        })
        .collect::<Vec<_>>();
    world.advance();
    for &id in &army {
        world.planning_budget = Some(0);
        world
            .issue_move(id, tile_position(160, 300))
            .expect("accepted");
    }
    let mut arrived_by = None;
    for tick in 0..6_000_u32 {
        if tick % 20 == 0 {
            for &id in &explorers {
                if world.movement_order(id).is_some() {
                    let _ = refused_order(&mut world, id, TileCoord::new(20, 20 + tick as i32 % 7));
                }
            }
        }
        world.advance();
        if army.iter().all(|id| {
            let unit = world.unit(*id).expect("soldier");
            unit.moving || world.movement_order(*id).is_none()
        }) {
            arrived_by = Some(tick);
            break;
        }
    }
    let waiting = army
        .iter()
        .filter(|id| world.unit(**id).expect("soldier").planning)
        .count();
    assert!(
        arrived_by.is_some(),
        "{waiting} of 20 soldiers still wait for a route; slots {:?}",
        world.route_slots.get(&player)
    );
}

/// F7: cancelling an entrance invalidates a region's sealed verdict, so a
/// fresh order crosses the opening immediately instead of reusing the closure.
#[test]
fn cancelling_a_proven_sealed_entrance_allows_a_fresh_move() {
    use crate::BuildingKind;

    let config = WorldConfig::new(512, 512, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    let wall = |world: &mut GameWorld, x, y, complete| {
        world
            .insert_building(
                PlayerId(0),
                BuildingKind::PalisadeWall,
                aoe_core::TileRect::from_xywh(x, y, 1, 1),
                complete,
            )
            .expect("wall")
    };
    for x in 199..=264 {
        wall(&mut world, x, 199, true);
        wall(&mut world, x, 201, true);
    }
    wall(&mut world, 264, 200, true);
    let entrance = wall(&mut world, 199, 200, false);
    assert!(world.tile_passable(TileCoord::new(199, 200)));
    world
        .start_foundation(entrance)
        .expect("start entrance wall");
    assert!(!world.tile_passable(TileCoord::new(199, 200)));
    let destination = tile_position(200, 200);
    // One hundred players share the fair budget; no issue-time fast work
    // is left. Serve their searches without moving the stacked test units.
    let mut units = Vec::new();
    world.fast_route_budget = Some(0);
    for player in 0..100 {
        let id = world
            .spawn_unit(PlayerId(player), tile_position(198, 200))
            .expect("unit");
        // Keep this routing fixture's hundred owners peaceful after arrival.
        world.units[world.lookup[&id]].state.stance = aoe_core::CombatStance::NoAttack;
        assert_eq!(world.issue_move(id, destination), Ok(true));
        units.push(id);
    }
    let id = units[0];
    for _ in 0..7 {
        world.serve_route_searches(u32::MAX, &mut Vec::new());
    }
    assert!(world.movement_order(id).is_none());
    assert_eq!(
        world.movement_failure(id),
        Some(GameWorldError::Unreachable)
    );
    world
        .issue_cancel_construction(PlayerId(0), entrance)
        .expect("cancel entrance");
    assert!(world.tile_passable(TileCoord::new(199, 200)));
    assert_eq!(world.issue_task_move(id, destination), Ok(true));
    assert_eq!(world.route_accounting_error(), None);
    // Only route planning matters here; remove the background pressure
    // before checking that the original unit actually crosses the opening.
    // They are removed rather than stopped: stopped, they would stand idle in
    // the one-tile corridor and spread out into the way of the unit under test.
    for other in units.into_iter().skip(1) {
        world.remove_unit(other);
    }
    for _ in 0..200 {
        world.advance();
        assert_eq!(world.movement_failure(id), None);
        if world.movement_order(id).is_none() {
            break;
        }
    }
    assert_eq!(world.unit(id).expect("unit").position, destination);
    assert_eq!(world.route_accounting_error(), None);
}

#[test]
fn waste_counts_a_march_blocked_by_a_sealed_ring() {
    let mut world = sealed_ring_world(512, 250, 250);
    let at = beside_ring(250, 250, 0);
    let id = world.spawn_unit(PlayerId(1), at).unwrap();
    world
        .spawn_villager(PlayerId(2), tile_position(20, 20))
        .unwrap();
    send_into_ring(&mut world, id, 250, 250);
    let minute = 60 * u64::from(world.config().tick_hz);
    world.tick = aoe_core::Tick(minute - 1);
    for _ in 0..=minute {
        world.planning_budget = Some(0);
        world.advance();
    }
    assert_eq!(world.unit(id).unwrap().position, at);
    let counts = world.counters();
    assert_eq!(counts["ai_stuck_unit_minutes"], 1);
    assert_eq!(counts["ai_stuck_unit_minutes_1"], 1);
    assert_eq!(counts["ai_stuck_unit_minutes_2"], 0);
    assert_eq!(counts["ai_march_reversals"], 0);
    assert_eq!(counts["ai_army_idle_minutes"], 0);
}
