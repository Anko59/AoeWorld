//! Where recruits gather (#1928): a point they can walk to, a few of them so
//! the crowd does not jam one tile, and no endless orders for a soldier that
//! stands near enough but cannot get closer.
use std::collections::{BTreeMap, BTreeSet};

use super::spearmen;
use crate::blackboard::Blackboard;
use crate::candidate::{Candidate, Decision, Reference};
use crate::config::Config;
use crate::context::Context;
use crate::play::combat::march::Purpose;
use crate::play::military;
use crate::tests::fake::{FakeWorld, Recorder, base, marching, with_context};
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

/// A strategy with a march of its own: it writes down whom it is given.
#[derive(Debug)]
struct Listener;

impl Candidate for Listener {
    fn name(&self) -> &'static str {
        "listener"
    }

    fn march(
        &self,
        ctx: &mut Context<'_>,
        army: &[Unit],
        _: Tile,
        goal: Tile,
        _: Purpose,
    ) -> Decision {
        for soldier in army {
            ctx.board.bump(&format!("given {} {goal:?}", soldier.id));
        }
        Ok(())
    }
}

/// Who marches where, who has settled and whose clock runs, with the army
/// listed by id and turned round.
#[test]
fn test_rally_reads_its_memories_for_an_army_in_any_order() {
    let here = (70, 70);
    let tick = 10_000;
    let stalled = tick - Config::default().march_stall_seconds * 20;
    let mut recruits = spearmen(300, 40, here);
    recruits[5].alive = false;
    recruits[6] = marching(306, here);
    let start = Blackboard {
        attacking: true,
        attack_members: BTreeSet::from([301, 302, 330]),
        mustered: BTreeMap::from([(303, 5), (331, 5), (500, 5)]),
        // 304 stood here for the whole interval and 308 for a tick, 306 walks
        // again and 307 stood elsewhere.
        rally_stuck: BTreeMap::from([
            (304, (here, stalled)),
            (306, (here, stalled)),
            (307, ((71, 70), stalled)),
            (308, (here, tick - 1)),
        ]),
        ..Blackboard::default()
    };
    let rally = |strategy: &'static dyn Candidate, backwards: bool| {
        let mut world = world_with(&recruits);
        world.tick = tick;
        if backwards {
            world.units.reverse();
        }
        let config = Config {
            strategy,
            ..Config::default()
        };
        let mut board = start.clone();
        let (done, seat) = with_context(&world, &[], &mut board, &config, military::rally);
        done.expect("the order budget holds");
        (seat.orders, board.rally_stuck, board.stats)
    };
    let (_, watched, stats) = rally(&Listener, false);
    let given: Vec<u32> = stats
        .keys()
        .filter_map(|key| key.strip_prefix("given ")?.split(' ').next()?.parse().ok())
        .collect();
    let left_out = [301, 302, 303, 304, 305, 330, 331];
    let expected: Vec<u32> = (300..340).filter(|id| !left_out.contains(id)).collect();
    // 306 walks and is given to the strategy all the same.
    assert_eq!(given, expected);
    assert_eq!(stats.get("rally_settled"), Some(&1));
    assert_eq!(watched.len(), expected.len() + 1);
    assert_eq!(watched[&304], (here, stalled));
    assert_eq!(watched[&308], (here, tick - 1));
    for id in [306, 307, 339] {
        assert_eq!(watched[&id], (here, tick), "{id}");
    }
    assert_eq!(rally(&Listener, true), rally(&Listener, false));
    let (orders, ..) = rally(&Reference, false);
    assert!(!orders.is_empty());
    assert_eq!(rally(&Reference, true), rally(&Reference, false));
}
