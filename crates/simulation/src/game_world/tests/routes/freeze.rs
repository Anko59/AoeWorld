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
        "{waiting} of 20 soldiers still wait for a route: {:?}",
        world.route_scheduler_stats()
    );
}
