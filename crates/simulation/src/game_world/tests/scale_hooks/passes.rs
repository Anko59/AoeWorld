//! The whole-population pass counters: diagnostics that count and change nothing.
use super::super::far_orders::{center, queue_after, wide_world};
use super::*;

mod idle;
fn count(world: &GameWorld, name: &str) -> crate::PassCount {
    world
        .pass_counts()
        .into_iter()
        .find_map(|(pass, count)| (pass == name).then_some(count))
        .expect("a named pass")
}

/// The entities a named pass went over, summed over its calls.
fn visits(world: &GameWorld, name: &str) -> u64 {
    count(world, name).visited
}

/// An unwatched twenty-militia march along row 50 under a human seat (player
/// 1), plain or attack-move.
fn ridden_march(attack_move: bool) -> GameWorld {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(1)]);
    let ids: Vec<_> = (0..20)
        .map(|n| {
            w.spawn_militia(PlayerId(0), center(30 + n % 5, 50 + n / 5))
                .unwrap()
        })
        .collect();
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        aoe_core::Formation::Line,
        center(230, 52),
        false,
        attack_move,
    )
    .unwrap();
    queue_after(&mut w, PlayerId(0), &ids, (230, 52), attack_move);
    w
}

fn rides(w: &GameWorld) -> bool {
    w.formations
        .iter()
        .any(|(&leader, group)| w.group_rides(leader, group))
}

/// Movers split by kind: a riding group's carrier steps and its placements
/// (plain or attack-move, never the other), and lone steps seen or unseen.
#[test]
fn pass_counts_split_movers_by_kind() {
    for attack_move in [false, true] {
        let mut w = ridden_march(attack_move);
        assert!(
            (1..=600).any(|_| {
                w.advance();
                rides(&w)
            }),
            "the unwatched group never rode"
        );
        let kind = if attack_move { "attack" } else { "plain" };
        let other = if attack_move { "plain" } else { "attack" };
        let placed = format!("rider_groups_placed_{kind}");
        // A rider's anchor sleeps while its route is ready (`doze_group`), so
        // its carrier steps only when it has no ready route.
        let groups = visits(&w, &placed);
        for _ in 0..64 {
            w.advance();
        }
        assert!(
            visits(&w, &placed) > groups,
            "{kind}: no riding group was placed in 64 riding ticks"
        );
        assert_eq!(
            visits(&w, &format!("rider_groups_placed_{other}")),
            0,
            "{kind}: a {other} group was counted as placed"
        );
        assert_eq!(
            visits(&w, "lone_steps_unseen"),
            0,
            "{kind}: a formed march counted a lone unseen step"
        );
    }

    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(0)]);
    // The person looks at the whole walk.
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(0),
        region: aoe_core::TileRect::from_xywh(20, 30, 60, 40),
        unit_zoom: true,
    }]);
    let walker = w.spawn_militia(PlayerId(0), center(30, 50)).unwrap();
    w.prepare_navigation(&|| false).unwrap();
    w.issue_move(walker, center(60, 50)).unwrap();
    let seen = visits(&w, "lone_steps_seen");
    let start = w.unit(walker).unwrap().position;
    // A lone route is searched before the first step: wait until it walks.
    assert!(
        (1..=200).any(|_| {
            w.advance();
            w.unit(walker).unwrap().position != start
        }),
        "the lone mover never walked"
    );
    assert!(
        visits(&w, "lone_steps_seen") > seen,
        "a lone mover in a person's view took no seen step"
    );
    assert_eq!(
        visits(&w, "lone_steps_unseen"),
        0,
        "a lone mover in a person's view counted an unseen step"
    );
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
