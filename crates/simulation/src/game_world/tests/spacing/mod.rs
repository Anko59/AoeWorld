//! Soft unit collision must preserve passage while ending persistent stacks.
use super::*;

mod avoidance;
mod settling;
mod stacking;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}
fn run(w: &mut GameWorld, ticks: usize) {
    for _ in 0..ticks {
        w.advance();
    }
}
// Isolate movement from idle correction, while retaining the authoritative
// tick's budget refill. Direct movement calls otherwise spend a lifetime cap.
fn movement_tick(w: &mut GameWorld) -> Vec<EntityId> {
    let changed = w.advance_movement();
    w.refill_route_budgets();
    changed
}
fn distance(a: WorldPosition, b: WorldPosition) -> i64 {
    let (x, y) = (
        i64::from(a.x) - i64::from(b.x),
        i64::from(a.y) - i64::from(b.y),
    );
    x * x + y * y
}
fn group(w: &mut GameWorld, stacked: bool) -> Vec<EntityId> {
    (0..10)
        .map(|i| {
            w.spawn_villager(PlayerId(0), at(30, if stacked { 30 } else { 25 + i }))
                .unwrap()
        })
        .collect()
}

#[test]
fn ten_villagers_share_a_click_but_arrive_at_distinct_radius_clear_positions() {
    let mut w = world();
    let ids = group(&mut w, false);
    for &id in &ids {
        w.issue_move(id, at(50, 30)).unwrap();
    }
    run(&mut w, 1000);
    let tiles = ids
        .iter()
        .map(|&id| w.unit(id).unwrap().position.tile_floor())
        .collect::<BTreeSet<_>>();
    let points = ids
        .iter()
        .map(|&id| {
            let p = w.unit(id).unwrap().position;
            (p.x, p.y)
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(points.len(), ids.len());
    for (i, &a) in ids.iter().enumerate() {
        for &b in &ids[i + 1..] {
            assert!(
                distance(w.unit(a).unwrap().position, w.unit(b).unwrap().position)
                    >= 410_i64.pow(2)
            );
        }
    }
    assert!(ids.iter().all(|&id| w.movement_order(id).is_none()));
    assert!(
        tiles
            .iter()
            .all(|t| t.x.abs_diff(50) <= 3 && t.y.abs_diff(30) <= 3)
    );
}

#[test]
fn spacing_replay_is_identical_across_one_and_four_workers() {
    let replay = || {
        let mut w = world();
        let ids = group(&mut w, true);
        run(&mut w, 200);
        for &id in &ids {
            w.issue_move(id, at(60, 30)).unwrap();
        }
        (0..900)
            .map(|_| {
                w.advance();
                w.canonical_hash()
            })
            .collect::<Vec<_>>()
    };
    let expected = replay();
    std::thread::scope(|scope| {
        let workers = (0..4).map(|_| scope.spawn(replay)).collect::<Vec<_>>();
        for worker in workers {
            assert_eq!(expected, worker.join().unwrap());
        }
    });
}
