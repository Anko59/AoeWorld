//! A Recall or Counter replaces the order of soldiers sent elsewhere or idle,
//! not of soldiers still walking an order to the same goal (#2246).
use aoe_sdk::Visibility;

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

/// Five raid points beside the goal, five seconds apart, for an army at
/// `at(n)` when the n-th comes: the orders it gets.
fn orders_while(at: impl Fn(i32) -> (i32, i32)) -> Vec<usize> {
    let mut board = Blackboard::default();
    let idle = spearmen(300, 14, (60, 60));
    new_event(Purpose::Recall, 100, &mut board);
    march_at(110, &idle, GOAL, Purpose::Recall, &mut board);
    (1..=5)
        .map(|n| {
            let tick = 110 + 100 * n as u64;
            new_event(Purpose::Recall, tick, &mut board);
            let army = walking(300, at(n));
            march_at(tick, &army, (200, 200 + n), Purpose::Recall, &mut board)
        })
        .collect()
}

/// The order still serves, but nobody gets anywhere on it: a crowd or a wall
/// holds them. They are told again, as before this rule.
#[test]
fn a_blocked_army_gets_a_new_order_and_a_walking_one_keeps_its_own() {
    assert_eq!(orders_while(|n| (60 + 5 * n, 60 + 5 * n)), vec![0; 5]);
    let blocked = orders_while(|_| (70, 70));
    assert_eq!(blocked[0], 0, "it may have just stopped");
    assert!(blocked.iter().sum::<usize>() >= 1, "{blocked:?}");
}

/// An army in the open whose goal lies in unknown ground: every destination
/// the server refuses, decision after decision.
fn refused_marches(purpose: Purpose, edge: Option<(i32, i32)>) -> Vec<(i32, i32)> {
    let army = spearmen(300, 14, (60, 60));
    let mut board = Blackboard {
        raid_started: 50,
        ..Default::default()
    };
    let mut asked = Vec::new();
    for decision in 0..6 {
        let mut world = FakeWorld::new(army.clone(), Vec::new());
        world.tick = 100 + 20 * decision;
        world.known_fn = Some(Box::new(|tile| tile.0 < 100 && tile.1 < 100));
        world.visibility_fn = Some(Box::new(|tile| {
            if tile.0 < 100 && tile.1 < 100 {
                Visibility::Visible
            } else {
                Visibility::Unexplored
            }
        }));
        world.route_fn = Some(Box::new(|from, to| {
            (to.0 < 100 && to.1 < 100).then(|| FakeWorld::straight(from, to))
        }));
        world.frontier_fn = Some(Box::new(move |_, _| edge));
        let (done, seat) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
            march(ctx, &army, (60, 60), GOAL, purpose)
        });
        done.expect("within budget");
        for (members, to, ..) in seat.formation_moves() {
            asked.push(to);
            if Some(to) != edge {
                // What the brain does with a refused destination.
                board.bad_moves.insert(to);
                for id in members {
                    board.marched.remove(&id);
                    board.march_sent.remove(&id);
                }
            }
        }
    }
    asked
}

#[test]
fn a_refused_guess_is_asked_once_and_the_army_goes_to_the_edge_of_known_land() {
    assert_eq!(
        refused_marches(Purpose::Attack, Some((63, 63))),
        vec![GOAL, (63, 63)]
    );
}
