//! Steps answered by a look-up or by the last stopper, against their sweeps.
use super::super::Scratch;
use super::*;
use crate::{UnitKind, UnitTask};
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

fn put(w: &mut GameWorld, id: EntityId, at: WorldPosition) {
    let index = w.lookup[&id];
    let old = w.units[index].state.position.tile_floor();
    w.units[index].state.position = at;
    let state = w.units[index].state;
    w.track_unit_step(id, old, &state);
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

/// Forty bodies of two players on sixteen tiles, many of them overlapping.
fn crowd() -> (GameWorld, Vec<EntityId>) {
    let mut w = field();
    let kinds = [
        UnitKind::Militia,
        UnitKind::Villager,
        UnitKind::Scout,
        UnitKind::Archer,
    ];
    let mut ids = Vec::new();
    for n in 0..40 {
        let at = WorldPosition::new(51_200 + n * 1733 % 4096, 51_200 + n * 2477 % 4096);
        let player = PlayerId((n / 4 % 2) as u16);
        let id = w.spawn_kind(player, kinds[n as usize % 4], at).unwrap();
        let index = w.lookup[&id];
        w.units[index].state.moving = n % 3 == 0;
        ids.push(id);
    }
    (w, ids)
}

#[test]
fn a_step_refused_by_the_look_up_is_refused_by_its_sweep() {
    let (mut w, ids) = crowd();
    let (mut refused, mut passed, mut overlapped) = (0, 0, 0);
    for id in ids {
        let index = w.lookup[&id];
        let from = w.units[index].state.position;
        block(&mut w, index, 40);
        let salt = w.tick.0.wrapping_add(u64::from(id.0));
        let cells = w.collisions.neighborhood(from, false, salt);
        let around = w.bodies_around(index, 90, &cells).unwrap();
        for dy in (-90..=90).step_by(30) {
            for dx in (-90..=90).step_by(30) {
                let to = WorldPosition::new(from.x + dx, from.y + dy);
                let swept = w.neighborhood_step_clear(index, from, to, &cells, None);
                let asked = w.neighborhood_step_clear(index, from, to, &cells, Some(&around));
                assert_eq!(asked, swept, "{id:?} by ({dx}, {dy})");
                if !w.step_around_clear(index, to, &around) {
                    refused += 1;
                } else if swept {
                    passed += 1;
                } else {
                    // A spawn may leave an overlap in either direction.
                    overlapped += 1;
                }
            }
        }
    }
    assert!(
        refused > 0 && passed > 0 && overlapped > 0,
        "{refused} refused, {passed} passed, {overlapped} overlapped"
    );
}

/// Compare the shared neighbours with a separate live sweep per heading.
/// In this field nobody is in a passing lane, even after a long block.
#[test]
fn a_sidestep_ends_in_the_same_place_with_and_without_the_look_up() {
    let (mut w, ids) = crowd();
    let mut spent = [0; 3];
    let mut sidesteps = 0;
    for id in ids {
        let index = w.lookup[&id];
        let from = w.units[index].state.position;
        block(&mut w, index, 40);
        for (dx, dy) in [(70, 0), (-50, 50), (0, -70), (-64, -20)] {
            let to = WorldPosition::new(from.x + dx, from.y + dy);
            let ends = [
                (0, UnitTask::Idle, true),
                (1, UnitTask::Moving, false),
                (2, UnitTask::Moving, true),
            ]
            .map(|(slot, task, shared)| {
                w.units[index].state.task = task;
                let before = work(&w);
                let end = w.avoid_with_plan(index, to, None, shared);
                spent[slot] += work(&w) - before;
                end
            });
            assert_eq!(ends[0], ends[1], "{id:?} by ({dx}, {dy})");
            assert_eq!(ends[0], ends[2], "{id:?} by ({dx}, {dy})");
            sidesteps += usize::from(ends[0] != to);
        }
        w.units[index].state.task = UnitTask::Idle;
    }
    assert!(sidesteps > 0);
    assert!(spent[0] < spent[1], "sweeps with and without: {spent:?}");
    assert!(spent[2] < spent[1], "traffic with and without: {spent:?}");
}

#[test]
fn a_boxed_in_body_sweeps_only_its_straight_step() {
    let mut w = field();
    let from = centre();
    let id = militia(&mut w, 0, from, (0, 0));
    let mut enemy = |at| militia(&mut w, 1, from, at);
    let east = enemy((410, 0));
    let sides = [(300, 300), (0, 410), (0, -410), (300, -300)].map(&mut enemy);
    let west = [(-410, 0), (-300, 300), (-300, -300)].map(&mut enemy);
    let index = w.lookup[&id];
    block(&mut w, index, 40);
    w.units[index].obstruction.as_mut().unwrap().stopper = Some(east);
    let to = WorldPosition::new(from.x + 60, from.y);
    let before = work(&w);
    assert!(!w.straight_step_clear(index, to, &Stopper::new(Some(east))));
    let straight = work(&w) - before;
    assert_eq!(w.avoid_unit_step(index, to), from);
    assert_eq!(work(&w) - before, 2 * straight, "no sidestep is swept");
    // The next decision looks again: the way back opens, then the way on.
    for enemy in west {
        w.remove_unit(enemy);
    }
    let back = WorldPosition::new(from.x - 60, from.y);
    assert_eq!(w.avoid_unit_step(w.lookup[&id], to), back);
    for enemy in sides.into_iter().chain([east]) {
        w.remove_unit(enemy);
    }
    assert_eq!(w.last_stopper(w.lookup[&id]), Some(east));
    assert_eq!(w.avoid_unit_step(w.lookup[&id], to), to);
}

type Body = Option<EntityId>;

/// Who stops the unit's straight step when `told` is asked first. Whether
/// anybody does is the answer of the plain sweep.
fn stopped_by(w: &GameWorld, id: EntityId, to: WorldPosition, told: Body) -> Body {
    let index = w.lookup[&id];
    let from = w.units[index].state.position;
    let stopper = Stopper::new(told);
    let clear = w.straight_step_clear(index, to, &stopper);
    assert_eq!(clear, w.local_unit_step_clear(index, from, to), "{told:?}");
    assert_eq!(clear, stopper.get().is_none(), "{told:?}");
    stopper.get()
}

#[test]
fn a_remembered_stopper_is_judged_as_it_stands_now() {
    let mut w = field();
    let from = centre();
    let to = WorldPosition::new(from.x + 60, from.y);
    let id = militia(&mut w, 0, from, (0, 0));
    let front = militia(&mut w, 1, from, (410, 0));
    assert_eq!(stopped_by(&w, id, to, Some(front)), Some(front));
    assert_eq!(stopped_by(&w, id, to, None), Some(front));
    // It walks on, comes back, and dies.
    put(&mut w, front, WorldPosition::new(from.x + 2000, from.y));
    assert_eq!(stopped_by(&w, id, to, Some(front)), None);
    put(&mut w, front, WorldPosition::new(from.x + 410, from.y));
    assert_eq!(stopped_by(&w, id, to, Some(front)), Some(front));
    let dead = w.lookup[&front];
    w.units[dead].state.hp = 0;
    assert_eq!(stopped_by(&w, id, to, Some(front)), None);
    // Another body stands in the way by then, also once the first is gone.
    let other = militia(&mut w, 1, from, (400, 100));
    assert_eq!(stopped_by(&w, id, to, Some(front)), Some(other));
    w.remove_unit(front);
    assert_eq!(stopped_by(&w, id, to, Some(front)), Some(other));
    w.remove_unit(other);
    // A friend is in the way only until the unit may squeeze past it.
    let friend = militia(&mut w, 0, from, (410, 0));
    assert_eq!(stopped_by(&w, id, to, Some(friend)), Some(friend));
    let index = w.lookup[&id];
    block(&mut w, index, 32);
    assert_eq!(stopped_by(&w, id, to, Some(friend)), None);
    // Near a tile with too many bodies to read, nobody is asked first.
    let last = militia(&mut w, 1, from, (400, -100));
    for _ in 0..33 {
        militia(&mut w, 1, from, (3000, 0));
    }
    assert!(w.collisions.overfull_near(from, to));
    assert_eq!(stopped_by(&w, id, to, Some(last)), Some(last));
}

#[test]
fn asking_any_body_first_changes_no_answer() {
    let (mut w, ids) = crowd();
    for &id in &ids {
        let index = w.lookup[&id];
        let from = w.units[index].state.position;
        block(&mut w, index, 40);
        for (dx, dy) in [(46, 0), (0, -46), (-33, 33)] {
            let to = WorldPosition::new(from.x + dx, from.y + dy);
            for &told in &ids {
                stopped_by(&w, id, to, Some(told));
            }
        }
    }
}

#[test]
fn a_body_still_in_the_way_spares_the_sweep() {
    let mut w = field();
    // The unit shares its tile with ten others; its stopper is on the next.
    let corner = WorldPosition::new(51 * 1024, 51 * 1024);
    let id = militia(&mut w, 0, corner, (-100, -100));
    for _ in 0..10 {
        militia(&mut w, 0, corner, (-900, -900));
    }
    let front = militia(&mut w, 1, corner, (200, 200));
    let index = w.lookup[&id];
    let to = WorldPosition::new(corner.x - 60, corner.y - 60);
    let cost = |told| {
        let before = work(&w);
        assert!(!w.straight_step_clear(index, to, &Stopper::new(told)));
        work(&w) - before
    };
    assert_eq!(cost(Some(front)), 2, "one tile and one body");
    assert!(cost(None) > 10);
}

#[test]
fn a_worker_hands_on_who_stopped_a_step() {
    for walks_on in [true, false] {
        let mut w = field();
        let from = centre();
        let [behind, front] = [0, 410].map(|x| {
            let id = militia(&mut w, 0, from, (x, 0));
            let goal = WorldPosition::new(from.x + x + 40 * 1024, from.y);
            w.issue_move(id, goal).unwrap();
            id
        });
        let mut scratch = Scratch::default();
        w.propose_steps_into(&[front, behind], 0, &mut scratch);
        let step = scratch.take_step(0).unwrap();
        assert_eq!(scratch.blocked.stopper, None);
        if walks_on {
            assert!(w.apply_step(step, &mut Vec::new(), &mut Vec::new()));
        }
        assert!(scratch.take_step(1).is_none());
        assert_eq!(scratch.blocked.stopper, Some(front));
        // The step is judged by where the front one is now.
        let index = w.lookup[&behind];
        let mut order = w.units[index].order.unwrap();
        let to = WorldPosition::new(from.x + 10, from.y);
        let (at, _) = w.refine_occupied_step(index, &mut order, to, 10, &scratch.blocked);
        assert_eq!(at == to, walks_on);
        assert_eq!(w.last_stopper(index), (!walks_on).then_some(front));
    }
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
fn the_first_four_sidestep_headings_also_share_one_body_query() {
    let mut w = field();
    let from = centre();
    let id = militia(&mut w, 0, from, (0, 0));
    // Already overlapping the eastern body. Leaving the overlap is legal,
    // deepening it is not, and the two lateral steps touch other bodies.
    for offset in [(400, 0), (0, 410), (0, -410)] {
        militia(&mut w, 1, from, offset);
    }
    let index = w.lookup[&id];
    block(&mut w, index, 1);
    let to = WorldPosition::new(from.x + 60, from.y);
    let before = work(&w);
    assert!(!w.straight_step_clear(index, to, &Stopper::new(None)));
    let straight = work(&w) - before;
    assert!(straight > 0);
    let before = work(&w);
    assert_eq!(w.avoid_unit_step(index, to), from);
    assert_eq!(work(&w) - before, straight);
    let cells = w.collisions.neighborhood(from, false, 0);
    let around = w.bodies_around(index, 60, &cells).unwrap();
    assert!(w.step_around_clear(index, to, &around));
    assert!(!w.around_sweep(index, to, &around, false));
    assert!(w.around_sweep(
        index,
        WorldPosition::new(from.x - 60, from.y),
        &around,
        false
    ));
}

#[test]
fn a_worker_can_prove_a_wait_but_an_opening_is_taken_on_this_tick() {
    let mut w = field();
    let from = centre();
    let id = militia(&mut w, 0, from, (0, 0));
    let index = w.lookup[&id];
    block(&mut w, index, 40);
    for offset in [(410, 0), (0, 410), (0, -410)] {
        militia(&mut w, 1, from, offset);
    }
    let back = militia(&mut w, 1, from, (-410, 0));
    let to = WorldPosition::new(from.x + 60, from.y);
    let fan = w.step_fan(index, to).unwrap();
    let plan = w.propose_sidestep(index, to).unwrap();
    let before = work(&w);
    assert_eq!(w.use_sidestep(index, fan, &plan), Some(from));
    assert_eq!(work(&w), before, "no live sweep for the wait");
    put(&mut w, back, WorldPosition::new(from.x - 1024, from.y));
    assert_eq!(w.use_sidestep(index, fan, &plan), None);
    let next = w.avoid_with_plan(index, to, Some(&plan), true);
    assert_eq!(next, WorldPosition::new(from.x - 60, from.y));
    let plan = w.propose_sidestep(index, to).unwrap();
    assert_eq!(w.use_sidestep(index, fan, &plan), Some(next));
    put(&mut w, back, WorldPosition::new(from.x - 410, from.y));
    assert_eq!(w.use_sidestep(index, fan, &plan), None);
    assert_eq!(w.avoid_with_plan(index, to, Some(&plan), true), from);
}

#[test]
fn a_worker_checks_the_nine_detour_exits_once_and_a_departure_invalidates_the_proof() {
    let mut w = field();
    let from = centre();
    let id = militia(&mut w, 0, from, (0, 0));
    let goal = WorldPosition::new(from.x + 1536, from.y);
    w.issue_move(id, goal).unwrap();
    let index = w.lookup[&id];
    for offset in [(-390, 0), (0, 390), (0, -390)] {
        militia(&mut w, 1, from, offset);
    }
    let east = militia(&mut w, 1, from, (390, 0));
    block(&mut w, index, 10);
    let mut scratch = Scratch::default();
    w.propose_steps_into(&[id], 0, &mut scratch);
    assert!(scratch.take_step(0).is_none());
    let proof = scratch.blocked.boxed.as_deref().unwrap();
    assert!(w.still_boxed(index, proof));

    let mut boxed = false;
    let before = work(&w);
    assert!(
        w.local_free_arrival_route(index, goal, &mut boxed)
            .is_none()
    );
    assert!(boxed);
    assert!(work(&w) - before >= 9);
    let before = work(&w);
    assert!(
        w.local_free_arrival_route(index, goal, &mut boxed)
            .is_none()
    );
    assert_eq!(work(&w), before);
    put(&mut w, east, WorldPosition::new(from.x + 4096, from.y));
    assert!(!w.still_boxed(index, proof));
    assert!(w.try_boxed(index).is_none());
    assert!(
        w.local_free_arrival_route(index, goal, &mut false)
            .is_some()
    );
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
