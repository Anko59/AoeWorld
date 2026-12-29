use super::*;

#[cfg(not(target_arch = "wasm32"))]
mod parallel;
use std::collections::VecDeque;

fn corner_fixture() -> (GameWorld, EntityId, WorldPosition, WorldPosition) {
    let config = WorldConfig::new(64, 64, Seed(7)).expect("config");
    let (mut world, id) = GameWorld::with_cavalry(config).expect("world");
    let start = WorldPosition::from_tile_center(TileCoord::new(10, 10)).expect("start");
    let corner = WorldPosition::from_tile_center(TileCoord::new(11, 11)).expect("corner");
    let destination = WorldPosition::from_tile_center(TileCoord::new(12, 11)).expect("target");
    let index = world.lookup[&id];
    world.units[index].state.position = start;
    world.units[index].state.previous_position = start;
    world.units[index].state.moving = true;
    world.units[index].route =
        VecDeque::from([WorldPosition::from_tile_center(TileCoord::new(12, 11)).unwrap()]);
    world.units[index].order = Some(MovementOrder {
        origin: start,
        destination,
        waypoint: corner,
        target_tile: TileCoord::new(12, 11),
        segment_length: crate::game_path::segment_length(
            i64::from(corner.x) - i64::from(start.x),
            i64::from(corner.y) - i64::from(start.y),
        ),
        travelled: 0,
        speed_carry: 0,
    });
    world.active_movers.insert(id);
    (world, id, corner, destination)
}

#[test]
fn short_segment_clamps_at_destination_without_banking_whole_credits() {
    let (mut world, id) =
        GameWorld::with_cavalry(WorldConfig::new(64, 64, Seed(7)).expect("config")).expect("world");
    let start = WorldPosition::from_tile_center(TileCoord::new(10, 10)).expect("start");
    let destination = WorldPosition::new(start.x + 10, start.y);
    let index = world.lookup[&id];
    world.units[index].state.position = start;
    world.units[index].state.previous_position = start;
    world.units[index].state.moving = true;
    world.units[index].order = Some(MovementOrder {
        origin: start,
        destination,
        waypoint: destination,
        target_tile: destination.tile_floor(),
        segment_length: 10,
        travelled: 0,
        speed_carry: 0,
    });
    world.active_movers.insert(id);

    world.advance();

    assert_eq!(world.unit(id).expect("unit").position, destination);
    assert!(!world.unit(id).expect("unit").moving);
    assert!(world.movement_order(id).is_none());
}

#[test]
fn physical_corner_replay_has_the_same_canonical_hash() {
    let (mut first, id_first, _, _) = corner_fixture();
    let (mut second, id_second, _, _) = corner_fixture();
    for _ in 0..20 {
        first.advance();
        second.advance();
    }
    assert_eq!(first.canonical_hash(), second.canonical_hash());
    assert_eq!(
        first.unit(id_first),
        second.unit(id_second).map(|unit| GameUnit {
            id: id_first,
            ..unit
        })
    );
}

#[test]
fn multi_waypoint_hundred_kilometers_finishes_in_666667_fractional_ticks() {
    check_waypoints(25_000, 666_667);
}

#[test]
fn fractional_speed_carries_across_waypoints() {
    check_waypoints(10, 267);
}

fn check_waypoints(legs: u32, ticks: u128) {
    let config = WorldConfig::new(64, 64, Seed(11)).expect("config");
    let (mut world, unit) = GameWorld::with_cavalry(config).expect("world");
    let start = world.unit(unit).expect("unit").position;
    let east = WorldPosition::from_tile_center(TileCoord::new(34, 32)).expect("east");
    let west = WorldPosition::from_tile_center(TileCoord::new(32, 32)).expect("west");
    let waypoints = (0..legs)
        .map(|leg| if leg % 2 == 0 { east } else { west })
        .collect::<Vec<_>>();
    assert!(
        world
            .issue_move_waypoints(unit, &waypoints)
            .expect("predetermined route")
    );

    let distance_subunits = u128::from(legs) * 2_048;
    let expected_ticks = (distance_subunits
        * u128::from(world.config().move_speed_subunits_per_tick_denominator))
    .div_ceil(u128::try_from(world.config().move_speed_subunits_per_tick).expect("positive speed"));
    assert_eq!(expected_ticks, ticks);
    let denominator = world.config().move_speed_subunits_per_tick_denominator;
    let mut previous_origin = start;
    let mut fractional_boundaries = 0_u64;
    let mut completed_at = None;
    for tick in 1..=expected_ticks {
        world.advance();
        if let Some(order) = world.movement_order(unit) {
            if order.origin != previous_origin {
                assert!(order.speed_carry < denominator);
                if order.speed_carry > 0 {
                    fractional_boundaries += 1;
                }
            }
            previous_origin = order.origin;
        } else {
            completed_at = Some(tick);
            assert_eq!(tick, expected_ticks);
        }
    }

    assert_eq!(completed_at, Some(expected_ticks));
    assert!(fractional_boundaries > 0);
    assert_eq!(world.movement_order(unit), None);
    assert_eq!(world.unit(unit).expect("unit").position, start);
}

#[test]
fn a_move_into_the_map_edge_band_snaps_inside_it_instead_of_being_rejected() {
    let config = WorldConfig::new(64, 64, Seed(7)).expect("config");
    let (mut world, id) = GameWorld::with_cavalry(config).expect("world");
    for beyond in [
        WorldPosition::new(-5_000, 70_000_000),
        WorldPosition::new(70_000_000, -5_000),
        WorldPosition::new(0, 0),
    ] {
        world.issue_move(id, beyond).expect("snapped, not rejected");
        let destination = world.movement_order(id).unwrap().destination;
        assert!(
            world.config().valid_ground_position(destination),
            "{destination:?}"
        );
        assert_ne!(destination, beyond);
    }
}
