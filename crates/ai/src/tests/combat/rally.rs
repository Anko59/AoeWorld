//! Where recruits gather (#1928): a point they can walk to, a few of them so
//! the crowd does not jam one tile, and no endless orders for a soldier that
//! stands near enough but cannot get closer.
use std::collections::BTreeSet;

use super::spearmen;
use crate::blackboard::Blackboard;

use crate::config::Config;

use crate::play::military;
use crate::tests::fake::{FakeWorld, Recorder, base, with_context};
use crate::view::{Tile, Unit};

fn world_with(recruits: &[Unit]) -> FakeWorld {
    let (mut units, buildings) = base(3);
    units.extend_from_slice(recruits);
    FakeWorld::new(units, buildings)
}

fn rally_at(world: &mut FakeWorld, board: &mut Blackboard, tick: u64) -> Recorder {
    world.tick = tick;
    let config = Config::default();
    let (done, seat) = with_context(world, &[], board, &config, military::rally);
    done.expect("the order budget holds");
    seat
}

fn goals(seat: &Recorder) -> BTreeSet<Tile> {
    seat.formation_moves().iter().map(|g| g.1).collect()
}

#[test]
fn test_recruits_spread_over_several_rally_tiles() {
    let recruits = spearmen(300, 8, (70, 70));
    let mut world = world_with(&recruits);
    let seat = rally_at(&mut world, &mut Blackboard::default(), 100);
    assert!(goals(&seat).len() >= 2, "{:?}", goals(&seat));
    let sent: usize = seat.formation_moves().iter().map(|g| g.0.len()).sum();
    assert_eq!(sent, 8);
}
