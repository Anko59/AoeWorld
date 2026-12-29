//! Exercise movement alone: idle separation must never repair these arrivals.
use super::*;

fn clearance(w: &GameWorld, ids: &[EntityId], tick: usize) {
    for (n, &a) in ids.iter().enumerate() {
        for &b in &ids[n + 1..] {
            assert!(
                distance(w.unit(a).unwrap().position, w.unit(b).unwrap().position)
                    >= i64::from(
                        w.unit(a).unwrap().kind.collision_radius()
                            + w.unit(b).unwrap().kind.collision_radius()
                    )
                    .pow(2),
                "overlap {a:?}/{b:?} at tick {tick}: {:?}/{:?}",
                w.unit(a).unwrap().position,
                w.unit(b).unwrap().position,
            );
        }
    }
}

#[test]
fn local_avoidance_two_groups_cross_without_merging_and_finish_in_bounded_time() {
    for perpendicular in [false, true] {
        let mut w = world();
        let mut ids = Vec::new();
        for n in 0..6 {
            let a = w.spawn_villager(PlayerId(0), at(30, 28 + n)).unwrap();
            let (start, end) = if perpendicular {
                (at(38 + n, 20), at(38 + n, 45))
            } else {
                (at(50, 28 + n), at(30, 28 + n))
            };
            let b = w.spawn_villager(PlayerId(0), start).unwrap();
            w.issue_move(a, at(55, 28 + n)).unwrap();
            w.issue_move(b, end).unwrap();
            ids.extend([a, b]);
        }
        for tick in 0..1500 {
            movement_tick(&mut w);
            clearance(&w, &ids, tick);
        }
        assert!(ids.iter().all(|&id| w.movement_order(id).is_none()));
    }
}
