//! The whole-population pass counters: diagnostics that count and change nothing.
use super::*;

mod idle;
fn count(world: &GameWorld, name: &str) -> crate::PassCount {
    world
        .pass_counts()
        .into_iter()
        .find_map(|(pass, count)| (pass == name).then_some(count))
        .expect("a named pass")
}

#[test]
fn pass_counts_name_the_eight_movement_passes() {
    let mut w = busy_world();
    let ids = [90, 92, 94, 96].map(|x| w.spawn_militia(PlayerId(0), at(x, 120)).unwrap());
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        aoe_core::Formation::Line,
        at(140, 120),
        false,
        false,
    )
    .unwrap();
    // With no human seat every group steers its members; with one, parking
    // (and its chased rebuild) runs too.
    for seats in [&[][..], &[PlayerId(1)][..]] {
        w.set_human_seats(seats);
        for _ in 0..8 {
            w.advance();
        }
    }
    for expected in [
        "movers_visited",
        "groups_visited",
        "members_steered",
        "route_waiter_scan",
        "lookahead_scan",
        "detached_scan",
        "chased_rebuild",
        "engage_filter",
    ] {
        assert!(
            count(&w, expected).calls > 0,
            "{expected} was never reached"
        );
    }
}

#[test]
fn collision_closed_accesses_only_subscribed_units() {
    collision_accesses_only_subscribed_units(false);
}

fn collision_accesses_only_subscribed_units(opened: bool) {
    let mut w = busy_world();
    // Idle bystanders a full scan would visit.
    for n in 0..100 {
        w.spawn_unit(PlayerId(0), at(150 + n % 10 * 2, 150 + n / 10 * 2))
            .unwrap();
    }
    let far = w.spawn_unit(PlayerId(0), at(200, 200)).unwrap();
    let index = w.lookup[&far];
    w.set_movement_error(index, Some(crate::GameWorldError::Unreachable));
    w.remember_unreachable(index, TileCoord::new(5, 5));
    let area = TileRect::new(TileCoord::new(10, 10), TileCoord::new(12, 12));
    w.units.reset_accesses();
    if opened {
        w.collision_opened(area);
    } else {
        w.collision_closed(area);
    }
    let accesses = w.units.accesses();
    // A closing clears every error, wherever the unit stands, but no memo.
    assert_eq!(w.units[index].last_movement_error, None);
    assert_eq!(w.units[index].unreachable_memo.is_none(), opened);
    let pass = if opened {
        "collision_opened"
    } else {
        "collision_closed"
    };
    let counted = count(&w, pass);
    assert_eq!(counted.calls, 1, "{pass}");
    assert!(counted.visited <= 4, "{pass} visited {}", counted.visited);
    // Measured at the store boundary, independently of pass/subscriber counts.
    // A bulk view charges all exposed slots; indexing charges one per access.
    // No timing threshold: even a read-only full scan must exceed this bound.
    assert!(w.units.len() > 100);
    assert!(accesses <= 16, "opened={opened}: {accesses} unit accesses");
}
