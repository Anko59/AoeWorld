//! An unwatched group's ride crosses leg joints (#1780 Task 2): a path that
//! ends short of the destination, or ahead of a queued leg, does not make the
//! members steer; only a final leg's last stretch does.
use super::*;
use aoe_core::Formation;

/// Ride refusals other than a route wait or the whole march ending: a joint or a queued leg's
/// last stretch must be refused for none of them (before Task 2 it was
/// refused as `near_end`).
fn refused_at_joint(w: &GameWorld) -> u64 {
    w.group_ride_refusals()
        .filter(|(reason, _)| !matches!(*reason, "route_wait" | "refused" | "route_done"))
        .map(|(_, total)| total)
        .sum()
}

fn unseen_army(w: &mut GameWorld) -> Vec<EntityId> {
    w.set_human_seats(&[PlayerId(1)]);
    let ids = (0..20)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(30 + n % 5, 50 + n / 5),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    w.prepare_navigation(&|| false).unwrap();
    ids
}

fn moving(w: &GameWorld, ids: &[EntityId]) -> usize {
    ids.iter().filter(|&&id| w.unit(id).unwrap().moving).count()
}

/// A march far enough that its route comes in pieces: the joints between
/// pieces are crossed riding, and only the final stretch steers members.
#[test]
fn a_group_rides_across_a_leg_joint() {
    let mut w = wide_world();
    let ids = unseen_army(&mut w);
    let destination = center(400, 52);
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        destination,
        false,
        false,
    )
    .unwrap();
    queue_after(&mut w, PlayerId(0), &ids, (400, 52), false);
    let leader = *w.formations.keys().next().unwrap();
    let tail = *ids.last().unwrap();
    let mut rode = 0;
    let mut starved = true;
    for _ in 0..30_000 {
        let rides = w
            .formations
            .get(&leader)
            .is_some_and(|group| w.group_rides(leader, group));
        let far = w.unit(leader).is_some_and(|u| {
            let (dx, dy) = (u.position.x - destination.x, u.position.y - destination.y);
            dx.abs().max(dy.abs()) > 60 * 1024
        });
        let ride_turn = (w.tick.0 + u64::from(leader.0)).is_multiple_of(w.config.ticks(16));
        let before = w.unit(tail).unwrap().position;
        // No continuation arrives until the carrier has reached the joint.
        if starved {
            w.fast_route_budget = Some(0);
            w.planning_budget = Some(0);
        }
        w.advance_movement();
        if !starved {
            w.refill_route_budgets();
        }
        if rides && far {
            rode += 1;
            assert!(
                ride_turn || w.unit(tail).unwrap().position == before,
                "a member was proposed away from the final stretch"
            );
        }
        if starved && w.waiting_for_route(w.lookup[&leader]) {
            starved = false;
            assert_eq!(
                refused_at_joint(&w),
                0,
                "the joint was refused as the end of the path before the route wait"
            );
        }
        if moving(&w, &ids) == 0 && w.tick.0 > 200 {
            break;
        }
    }
    assert!(rode > 0, "the group never rode");
    assert_eq!(moving(&w, &ids), 0, "the march did not end");
    assert_eq!(
        refused_at_joint(&w),
        0,
        "a leg joint was refused as the end of the path"
    );
}

/// A queued leg's last stretch ends by placement on its slots, as a final
/// leg's does, and the next leg starts at once.
#[test]
fn a_queued_leg_rides_to_its_end_and_the_next_starts() {
    let mut w = wide_world();
    let ids = unseen_army(&mut w);
    let (first, second) = (center(150, 52), center(150, 110));
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, first, false, false)
        .unwrap();
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, second, true, false)
        .unwrap();
    let leader = *w.formations.keys().next().unwrap();
    let mut started = None;
    for _ in 0..20_000 {
        w.advance_movement();
        w.refill_route_budgets();
        if started.is_none() && w.movement_goal(leader) == Some(second) {
            started = Some(w.tick.0);
            // The next leg is ordered the tick the first one ends.
            assert!(
                w.unit(leader).unwrap().moving,
                "the next leg did not start at once"
            );
        }
        if started.is_some() && moving(&w, &ids) == 0 {
            break;
        }
    }
    assert!(started.is_some(), "the queued leg never started");
    assert_eq!(moving(&w, &ids), 0, "the march did not end");
    assert_eq!(
        refused_at_joint(&w),
        0,
        "a queued leg's last stretch was refused: {:?}",
        w.group_ride_refusals()
            .filter(|(_, n)| *n > 0)
            .collect::<Vec<_>>()
    );
}
