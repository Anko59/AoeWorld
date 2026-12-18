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
fn a_bad_destination_or_a_change_of_position_does_not_confirm_a_blocked_exit() {
    for (result, moved) in [
        (CommandResult::RejectedInvalidDestination, false),
        (CommandResult::Accepted, false),
        (CommandResult::RejectedUnreachable, true),
    ] {
        let mut world = quiet(4);
        let mut brain = route();
        let first = play(&world, &mut brain, &[]);
        world.tick += 5;
        let second = play(
            &world,
            &mut brain,
            &[reply(&first, CommandResult::RejectedUnreachable)],
        );
        if moved {
            world.units.last_mut().unwrap().x += 1;
        }
        world.tick += 5;
        let third = play(&world, &mut brain, &[reply(&second, result)]);
        assert!(!automatic(&third));
        assert_eq!(moves_of(&third, 100), [(30, 50)]);
        world.tick += 5;
        let fourth = play(
            &world,
            &mut brain,
            &[reply(&third, CommandResult::RejectedUnreachable)],
        );
        assert_eq!(moves_of(&fourth, 100), [(50, 30)]);
    }
}

#[test]
fn an_ineligible_civilisation_scout_keeps_using_manual_orders() {
    let mut world = quiet(4);
    let mut rules = aoe_simulation::civilisation::CivilisationRules::new(1);
    rules.set_starting_scout(aoe_simulation::UnitKind::Militia);
    world.civilisation = Some(aoe_sdk::rules::Civilisation::from_rules(rules));
    world.units.last_mut().unwrap().kind = UnitKind::Militia;
    world.units.last_mut().unwrap().can_auto_scout = false;
    let mut brain = route();
    let first = play(&world, &mut brain, &[]);
    let second = play(
        &world,
        &mut brain,
        &[reply(&first, CommandResult::RejectedUnreachable)],
    );
    let third = play(
        &world,
        &mut brain,
        &[reply(&second, CommandResult::RejectedUnreachable)],
    );
    assert!(!automatic(&third));
    assert_eq!(moves_of(&third, 100), [(30, 50)]);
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

#[test]
fn a_delayed_verdict_cannot_confirm_the_replacement_ride() {
    let mut world = quiet(4);
    let mut brain = route();
    // Use one recorder so the sequences increase across decisions.
    let mut seat = Recorder::default();
    brain.decide(&world, &[], &mut seat);
    world.tick += 5;
    brain.decide(&world, &[], &mut seat);
    let refusals: Vec<_> = seat
        .orders
        .iter()
        .enumerate()
        .filter(|(_, order)| {
            matches!(
                order,
                Order::Move {
                    unit: EntityId(100),
                    ..
                }
            )
        })
        .map(|(i, _)| order_result(i as u64 + 1, CommandResult::RejectedUnreachable))
        .collect();
    assert_eq!(refusals.len(), 2);
    world.tick += 5;
    brain.decide(&world, &refusals, &mut seat);
    assert!(!automatic(&seat));
    assert_eq!(moves_of(&seat, 100), [(70, 50), (50, 70), (30, 50)]);
}

#[test]
fn an_unsent_move_neither_consumes_a_waypoint_nor_starts_a_ride() {
    let world = quiet(4);
    let mut brain = route();
    let (result, seat) =
        crate::tests::fake::with_context(&world, &[], &mut brain.board, &brain.config, |ctx| {
            ctx.order_limit = 0;
            crate::play::scouting::ScoutManager::default().step(ctx)
        });
    assert!(result.is_err());
    assert!(seat.orders.is_empty());
    assert!(brain.board.scout_legs.is_empty());
    assert_eq!(moves_of(&play(&world, &mut brain, &[]), 100), [(70, 50)]);
}
