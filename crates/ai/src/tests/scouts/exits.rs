//! Extend the refused frontier and off-view rides in ai/tests/test_navigation.py.
use super::*;
use aoe_sdk::{EntityId, Order};

fn route() -> Brain {
    let mut brain = Brain::new(Config::default());
    brain.board.scout_waypoints = vec![(70, 50), (50, 70), (30, 50), (50, 30)];
    brain
}

fn reply(seat: &Recorder, result: CommandResult) -> aoe_sdk::Event {
    let i = seat
        .orders
        .iter()
        .position(|o| {
            matches!(
                o,
                Order::Move {
                    unit: EntityId(100),
                    ..
                }
            )
        })
        .unwrap();
    order_result(i as u64 + 1, result)
}

fn automatic(seat: &Recorder) -> bool {
    seat.orders.contains(&Order::AutoScout {
        unit: EntityId(100),
        enabled: true,
    })
}

#[test]
fn two_unreachable_routes_from_the_same_tile_switch_to_local_exploration() {
    let mut world = quiet(4);
    let mut brain = route();
    let first = play(&world, &mut brain, &[]);
    world.tick += 5;
    let second = play(
        &world,
        &mut brain,
        &[reply(&first, CommandResult::RejectedUnreachable)],
    );
    assert_eq!(moves_of(&second, 100), [(50, 70)]);
    world.tick += 5;
    let third = play(
        &world,
        &mut brain,
        &[reply(&second, CommandResult::RejectedUnreachable)],
    );
    assert!(automatic(&third));
    assert!(third.moves().is_empty());

    // An idle auto scout may be searching or waiting for the fog to change.
    world.units.last_mut().unwrap().auto_scout = true;
    world.tick += 5;
    let searching = play(&world, &mut brain, &[]);
    assert!(!automatic(&searching));
    assert!(searching.moves().is_empty());
    world.units.last_mut().unwrap().auto_scout = false;
    world.tick += 5;
    let resumed = play(&world, &mut brain, &[]);
    assert_eq!(moves_of(&resumed, 100), [(30, 50)]);
}

#[test]
fn a_frontier_that_would_reverse_the_same_ride_advances_the_itinerary() {
    let mut world = quiet(4);
    world.route_fn = Some(Box::new(|from, to| {
        (to != (70, 50)).then(|| vec![from, to])
    }));
    world.frontier_fn = Some(Box::new(|from, _| {
        Some(if from == (50, 50) { (51, 50) } else { (50, 50) })
    }));
    let mut brain = route();
    let first = play(&world, &mut brain, &[]);
    assert_eq!(moves_of(&first, 100), [(51, 50)]);
    world.units.last_mut().unwrap().x = 51;
    world.tick += 20;
    let second = play(
        &world,
        &mut brain,
        &[reply(&first, CommandResult::Accepted)],
    );
    assert!(!moves_of(&second, 100).contains(&(50, 50)));
    world.tick += 5;
    assert_eq!(moves_of(&play(&world, &mut brain, &[]), 100), [(50, 70)]);
}
