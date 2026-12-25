//! A Recall or Counter replaces the order of soldiers sent elsewhere or idle,
//! not of soldiers still walking an order to the same goal (#2246).
use aoe_sdk::{EntityId, Order, TileCoord, Visibility};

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

/// A recall of `army` from (60, 60) toward `GOAL`, then a fresh raid whose
/// point is `next` while the soldiers walk at `tile`: how many orders replace.
fn recalled_again(tile: (i32, i32), next: (i32, i32)) -> usize {
    let mut board = Blackboard::default();
    let idle = spearmen(300, 14, (60, 60));
    new_event(Purpose::Recall, 100, &mut board);
    assert_eq!(
        march_at(110, &idle, GOAL, Purpose::Recall, &mut board),
        1,
        "the first recall is ordered"
    );
    new_event(Purpose::Recall, 200, &mut board);
    let army = walking(300, tile);
    march_at(210, &army, next, Purpose::Recall, &mut board)
}

#[test]
fn a_recalled_army_keeps_its_order_while_the_raid_moves_about_the_same_town() {
    // The first hop goes to (93, 93) on the way to (200, 200).
    assert_eq!(recalled_again((70, 70), (215, 190)), 0, "beside its goal");
    assert_eq!(recalled_again((70, 70), (95, 80)), 0, "it passes by there");
    assert_eq!(
        recalled_again((70, 70), (200, 150)),
        0,
        "its hop is on the way"
    );
}

#[test]
fn a_recalled_army_is_turned_when_it_is_needed_elsewhere() {
    assert_eq!(recalled_again((70, 70), (20, 20)), 1, "behind it");
    assert_eq!(recalled_again((70, 70), (200, 20)), 1, "far to one side");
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

/// A recalled soldier stood idle at home and was sent away to muster: the
/// recall it once followed says nothing about where it walks now.
#[test]
fn a_soldier_sent_away_by_another_order_is_called_back_by_a_new_raid() {
    let mut board = Blackboard::default();
    let idle = spearmen(300, 14, (60, 60));
    new_event(Purpose::Recall, 100, &mut board);
    march_at(110, &idle, GOAL, Purpose::Recall, &mut board);
    let world = FakeWorld::new(walking(300, (190, 190)), Vec::new());
    with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        ctx.order(
            "muster",
            Order::FormationMove {
                units: (300..314).map(EntityId).collect(),
                formation: ctx.config.army_formation,
                to: TileCoord::new(60, 60),
                queued: false,
                attack_move: true,
            },
        )
    });
    new_event(Purpose::Recall, 900, &mut board);
    let army = walking(300, (150, 150));
    assert_eq!(
        march_at(910, &army, (205, 205), Purpose::Recall, &mut board),
        1
    );
}

/// The walkers' next recall is measured from the order they hold, so a point
/// that creeps away a few tiles at a time still turns them in the end.
#[test]
fn a_raid_that_creeps_away_turns_the_army_once() {
    let mut board = Blackboard::default();
    let idle = spearmen(300, 14, (60, 60));
    new_event(Purpose::Recall, 100, &mut board);
    march_at(110, &idle, (100, 60), Purpose::Recall, &mut board);
    let mut orders = Vec::new();
    for step in 1..=6 {
        let army = walking(300, (64 + 3 * step, 60));
        let tick = 100 + 100 * step as u64;
        new_event(Purpose::Recall, tick, &mut board);
        let goal = (100, 60 + 10 * step);
        orders.push(march_at(tick, &army, goal, Purpose::Recall, &mut board));
    }
    // The point has left the way of the first order after 30 tiles; the
    // second order then serves the rest.
    assert_eq!(orders, vec![0, 0, 1, 0, 0, 0]);
}

#[test]
fn a_counter_attack_still_follows_its_exact_goal() {
    let mut board = Blackboard::default();
    let idle = spearmen(300, 14, (60, 60));
    new_event(Purpose::Counter, 100, &mut board);
    march_at(110, &idle, GOAL, Purpose::Counter, &mut board);
    new_event(Purpose::Counter, 200, &mut board);
    let army = walking(300, (70, 70));
    assert_eq!(
        march_at(210, &army, (205, 200), Purpose::Counter, &mut board),
        1
    );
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

#[test]
fn a_refused_guess_without_other_ground_is_dropped() {
    assert_eq!(refused_marches(Purpose::Attack, None), vec![GOAL]);
    // A recall steps one hop toward the raid, blind: asked once too.
    assert_eq!(refused_marches(Purpose::Recall, None), vec![(94, 94)]);
}
