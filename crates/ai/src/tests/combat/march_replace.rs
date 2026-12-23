//! A Recall or Counter replaces the order of soldiers sent elsewhere or idle,
//! not of soldiers still walking an order to the same goal (#2246).
use super::spearmen;
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::play::combat::march::{Purpose, march};
use crate::tests::fake::{FakeWorld, with_context};
use crate::view::Unit;

const GOAL: (i32, i32) = (200, 200);

/// One `march` of `army` toward `goal` at `tick`; the formation orders sent.
fn march_at(
    tick: u64,
    army: &[Unit],
    goal: (i32, i32),
    purpose: Purpose,
    board: &mut Blackboard,
) -> usize {
    let mut world = FakeWorld::new(army.to_vec(), Vec::new());
    world.tick = tick;
    let (done, seat) = with_context(&world, &[], board, &Config::default(), |ctx| {
        march(ctx, army, (60, 60), goal, purpose)
    });
    done.expect("within budget");
    seat.formation_moves().len()
}

/// The army after it walked on: not idle, further along the way.
fn walking(first: u32, tile: (i32, i32)) -> Vec<Unit> {
    let mut army = spearmen(first, 14, tile);
    for unit in &mut army {
        unit.idle = false;
    }
    army
}

/// A new raid (or launch) begins at `tick`.
fn new_event(purpose: Purpose, tick: u64, board: &mut Blackboard) {
    match purpose {
        Purpose::Recall => board.raid_started = tick as i64,
        _ => board.attack_launch_tick = tick,
    }
}

#[test]
fn test_a_walking_army_keeps_its_hop_across_repeated_events_of_the_same_goal() {
    for purpose in [Purpose::Recall, Purpose::Counter] {
        let mut board = Blackboard::default();
        let idle = spearmen(300, 14, (60, 60));
        new_event(purpose, 100, &mut board);
        assert_eq!(march_at(110, &idle, GOAL, purpose, &mut board), 1);
        for (event, tick) in [(200, 210), (300, 310), (400, 410)] {
            new_event(purpose, event, &mut board);
            assert_eq!(
                march_at(tick, &walking(300, (90, 90)), GOAL, purpose, &mut board),
                0,
                "{purpose:?}: the order they walk stands"
            );
        }
    }
}

#[test]
fn test_a_walking_army_is_redirected_when_the_goal_changes() {
    for purpose in [Purpose::Recall, Purpose::Counter] {
        let mut board = Blackboard::default();
        let idle = spearmen(300, 14, (60, 60));
        new_event(purpose, 100, &mut board);
        assert_eq!(march_at(110, &idle, GOAL, purpose, &mut board), 1);
        new_event(purpose, 200, &mut board);
        assert_eq!(
            march_at(210, &walking(300, (90, 90)), (60, 220), purpose, &mut board),
            1,
            "{purpose:?}: another target replaces the order"
        );
    }
}

#[test]
fn test_an_army_that_arrived_or_stopped_is_sent_again_by_the_next_event() {
    for purpose in [Purpose::Recall, Purpose::Counter] {
        let mut board = Blackboard::default();
        let idle = spearmen(300, 14, (60, 60));
        new_event(purpose, 100, &mut board);
        assert_eq!(march_at(110, &idle, GOAL, purpose, &mut board), 1);
        new_event(purpose, 200, &mut board);
        let stopped = spearmen(300, 14, (100, 100));
        assert_eq!(
            march_at(210, &stopped, GOAL, purpose, &mut board),
            1,
            "{purpose:?}: idle soldiers take the hop of the new event"
        );
    }
}

#[test]
fn routine_marches_take_only_the_idle_members_of_a_mixed_cell() {
    for purpose in [Purpose::Attack, Purpose::Rally] {
        let mut army = walking(300, (60, 60));
        army[3].idle = true;
        army[8].idle = true;
        army[8].attack_target = Some(900);
        let mut board = Blackboard::default();
        new_event(purpose, 200, &mut board);
        assert_eq!(march_at(210, &army, GOAL, purpose, &mut board), 1);
        assert_eq!(board.marched.keys().copied().collect::<Vec<_>>(), vec![303]);
    }
}
