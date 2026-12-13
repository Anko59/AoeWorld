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
    let (done, seat) = with_context(world, &[], board, &config, |ctx| military::rally(ctx));
    done.expect("the order budget holds");
    seat
}

fn goals(seat: &Recorder) -> BTreeSet<Tile> {
    seat.formation_moves().iter().map(|g| g.1).collect()
}

#[test]
fn test_recruits_do_not_gather_on_a_tile_nobody_can_reach() {
    let recruits = spearmen(300, 4, (70, 70));
    let mut world = world_with(&recruits);
    let first = goals(&rally_at(&mut world, &mut Blackboard::default(), 100));
    assert!(!first.is_empty());
    let blocked: BTreeSet<Tile> = first.clone();
    let mut world = world_with(&recruits);
    world.route_fn = Some(Box::new(move |from, to| {
        (!blocked.contains(&to)).then(|| FakeWorld::straight(from, to))
    }));
    let second = goals(&rally_at(&mut world, &mut Blackboard::default(), 100));
    assert!(!second.is_empty());
    assert!(second.is_disjoint(&first));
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

#[test]
fn test_a_recruit_stuck_near_the_rally_point_is_left_alone() {
    let recruits = spearmen(300, 1, (70, 70));
    let mut world = world_with(&recruits);
    let mut board = Blackboard::default();
    let config = Config::default();
    let stall = config.march_stall_seconds * 20;
    assert!(
        !rally_at(&mut world, &mut board, 100)
            .formation_moves()
            .is_empty()
    );
    // It never moved: after the stall interval it counts as arrived.
    assert!(
        rally_at(&mut world, &mut board, 100 + stall + 1)
            .formation_moves()
            .is_empty()
    );
    assert_eq!(board.stats.get("rally_settled"), Some(&1));
}
