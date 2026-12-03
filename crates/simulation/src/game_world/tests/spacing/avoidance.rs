//! Exercise movement alone: idle separation must never repair these arrivals.
use super::*;

#[test]
fn a_short_move_to_an_occupied_tile_does_not_cancel_at_its_origin() {
    let mut w = world();
    let origin = at(30, 30);
    let click = at(31, 30);
    let scout = w.spawn_unit(PlayerId(0), origin).unwrap();
    let occupant = w.spawn_villager(PlayerId(0), click).unwrap();
    w.issue_move(scout, click).unwrap();
    // Tick zero is an arrival-retry tick for this scout. The nearest free
    // tile search must not turn the new order into a move to its own origin.
    movement_tick(&mut w);
    assert_ne!(w.unit(scout).unwrap().position, origin);
    for tick in 0..100 {
        movement_tick(&mut w);
        clearance(&w, &[scout, occupant], tick);
    }
    let arrival = w.unit(scout).unwrap().position;
    // Measured: the scout settles exactly half a tile beside the occupant,
    // clear of the scout (256) plus villager (205) radii.
    assert_eq!(arrival, WorldPosition::new(32_768, 31_232));
    assert_eq!(
        distance(arrival, w.unit(occupant).unwrap().position),
        512_i64.pow(2)
    );
    assert!(distance(arrival, w.unit(occupant).unwrap().position) >= 461_i64.pow(2));
    assert!(w.movement_order(scout).is_none());
    assert_eq!(w.movement_failure(scout), None);
    assert_eq!(w.unit(occupant).unwrap().position, click);
}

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
fn local_avoidance_passes_a_line_of_idle_units_without_merging_or_pushing() {
    let mut w = world();
    let idle = (27..=33)
        .map(|y| w.spawn_villager(PlayerId(0), at(40, y)).unwrap())
        .collect::<Vec<_>>();
    let mover = w.spawn_villager(PlayerId(0), at(30, 30)).unwrap();
    let mut ids = idle.clone();
    ids.push(mover);
    w.issue_move(mover, at(50, 30)).unwrap();
    for tick in 0..1200 {
        movement_tick(&mut w);
        clearance(&w, &ids, tick);
    }
    assert_eq!(w.unit(mover).unwrap().position, at(50, 30));
    for (&id, y) in idle.iter().zip(27..=33) {
        assert_eq!(w.unit(id).unwrap().position, at(40, y));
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
