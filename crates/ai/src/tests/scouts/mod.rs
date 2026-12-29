//! The scout manager through `Brain::decide`, ported from the scouting cases
//! of `ai/tests/test_logic.py` and `ai/tests/test_navigation.py`; bridges are
//! in their own file (`test_bridges.py`).
mod bridges;
mod exits;

use aoe_sdk::{CommandResult, UnitKind};

use crate::brain::Brain;
use crate::config::Config;

use crate::tests::fake::{FakeWorld, Recorder, base, order_result, unit_of};
use crate::tests::play::{eco, play};
use crate::view::Tile;

/// A world whose economy does nothing, so every move is the scout's.
fn quiet(villagers: u32) -> FakeWorld {
    let (units, buildings) = base(villagers);
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(eco(0, 0, 100, 5, 20));
    world
}

/// The moves ordered for the unit `id`.
fn moves_of(seat: &Recorder, id: u32) -> Vec<Tile> {
    seat.moves()
        .into_iter()
        .filter(|m| m.0 == id)
        .map(|m| m.1)
        .collect()
}

// ----- ai/tests/test_navigation.py ------------------------------------------

/// `frontier_world`: the scout 200 beside the Town Center, a river past x = 55
/// toward (200, 50) with the frontier at (70, 50).
fn frontier_world(tick: u64) -> FakeWorld {
    let (mut units, buildings) = base(12);
    units.push(unit_of(200, UnitKind::Scout, (50, 50)));
    let mut world = FakeWorld::new(units, buildings);
    world.tick = tick;
    world.economy = Some(eco(200, 200, 100, 14, 30));
    world.route_fn = Some(Box::new(|from, to| {
        (to != (200, 50)).then(|| vec![from, to])
    }));
    world.frontier_fn = Some(Box::new(|_, _| Some((70, 50))));
    world
}

/// The brain after its first frontier ride, and the sequence of that order.
fn first_frontier() -> (Brain, u64) {
    let mut brain = Brain::new(Config::default());
    brain.board.scout_waypoints = vec![(200, 50)];
    let seat = play(&frontier_world(100), &mut brain, &[]);
    assert_eq!(moves_of(&seat, 200), vec![(70, 50)]);
    let sequence = seat
        .moves()
        .iter()
        .position(|m| m.0 == 200)
        .map(|i| i as u64 + 1)
        .expect("the scout rides");
    (brain, sequence)
}

#[test]
fn test_an_idle_scout_does_not_repeat_the_same_unreached_frontier_forever() {
    let (mut brain, _) = first_frontier();
    let seat = play(&frontier_world(200), &mut brain, &[]);
    let moves = moves_of(&seat, 200);
    assert!(!moves.is_empty() && moves.iter().all(|m| *m != (70, 50)));
}
