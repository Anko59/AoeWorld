//! Steps answered by a look-up or by the last stopper, against their sweeps.
use super::super::Scratch;
use super::*;
use crate::UnitKind;
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, WorldConfig};

fn field() -> GameWorld {
    GameWorld::new(WorldConfig::new(256, 256, Seed(0)).unwrap()).unwrap()
}

fn centre() -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(50, 50)).unwrap()
}

fn militia(w: &mut GameWorld, player: u16, from: WorldPosition, (x, y): (i32, i32)) -> EntityId {
    let at = WorldPosition::new(from.x + x, from.y + y);
    w.spawn_kind(PlayerId(player), UnitKind::Militia, at)
        .unwrap()
}

/// The unit stays blocked on its way far to the east.
fn block(w: &mut GameWorld, index: usize, ticks: u32) {
    let from = w.units[index].state.position;
    for _ in 0..ticks {
        w.tick.0 += 1;
        w.record_obstruction_towards(index, WorldPosition::new(from.x + 20_000, from.y));
    }
}

fn work(w: &GameWorld) -> u64 {
    w.route_scheduler_stats().metrics.group_collision_work
}

#[test]
fn crossing_crowds_play_the_same_game_whoever_is_asked_first() {
    let play = |threads, remember: bool| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let mut w = field();
            // Enough lone movers for the workers to share them out.
            for n in 0..320 {
                let (side, place) = (n % 2, n / 2);
                let at = WorldPosition::new(
                    (40 + 6 * side) * 1024 + place % 10 * 512,
                    40 * 1024 + place / 10 * 512,
                );
                let id = w.spawn_villager(PlayerId(side as u16), at).unwrap();
                let goal = WorldPosition::new(at.x + (1 - 2 * side) * 20 * 1024, at.y);
                w.issue_move(id, goal).unwrap();
            }
            let mut hashes = Vec::new();
            let mut remembered = 0;
            for _ in 0..60 {
                w.advance();
                hashes.push(w.canonical_hash());
                for index in 0..w.units.len() {
                    if let Some(obstruction) = &mut w.units.unreported(index).obstruction {
                        remembered += usize::from(obstruction.stopper.is_some());
                        if !remember {
                            obstruction.stopper = None;
                        }
                    }
                }
            }
            (hashes, remembered)
        })
    };
    let (hashes, remembered) = play(1, true);
    assert!(remembered > 0);
    assert_eq!(play(1, false).0, hashes);
    assert_eq!(play(4, true), (hashes, remembered));
}

#[test]
fn the_worker_finds_an_open_detour_and_a_new_arrival_reopens_the_search() {
    let mut w = field();
    let from = centre();
    let id = militia(&mut w, 0, from, (0, 0));
    let goal = WorldPosition::new(from.x + 1024, from.y);
    assert_eq!(w.issue_move(id, goal), Ok(true));
    let index = w.lookup[&id];
    militia(&mut w, 1, from, (410, 0));
    let ticks = 8 / u32::from(w.config.reference_ticks_per_tick());
    block(&mut w, index, ticks);
    let mut scratch = Scratch::default();
    w.propose_steps_into(&[id], 0, &mut scratch);
    assert!(scratch.take_step(0).is_none());
    let plan = scratch.blocked.detour.as_deref().expect("open rejoin");
    w.record_unit_obstruction(index);
    let before = work(&w);
    let path = w.use_detour(index, goal, plan).unwrap();
    assert_eq!(work(&w), before, "the live turn did not repeat the search");
    assert!(path.len() > 1);
    assert_eq!(path.back(), Some(&goal));
    assert_ne!(path[0].y, from.y);
    assert!(w.use_detour(index, from, plan).is_none());
    let first = path[0];
    militia(&mut w, 1, from, (first.x - from.x, first.y - from.y));
    assert!(w.use_detour(index, goal, plan).is_none());
    let mut order = w.units[index].order.unwrap();
    let before = work(&w);
    assert!(w.refine_unit_route(index, &mut order, &mut false, Some(plan)));
    assert!(work(&w) > before);
    assert_ne!(order.waypoint, first);
}
