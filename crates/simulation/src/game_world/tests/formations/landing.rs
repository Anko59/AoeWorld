//! An unwatched group keeps riding where its members can walk (#1524 W1):
//! open ground between a member and its slot is judged tile by tile, and a
//! final slot in a wood is taken beside it, instead of refusing the whole
//! group's placement every turn.
use super::*;
use aoe_core::Formation;

fn wood(w: &mut GameWorld, xs: std::ops::Range<i32>, ys: std::ops::Range<i32>) {
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in xs {
            for y in ys.clone() {
                let node = aoe_map::ResourceNode::starting(
                    TileCoord::new(x, y),
                    aoe_map::ResourceKind::Wood,
                )
                .unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
            }
        }
    }
}

fn refused(w: &GameWorld) -> u64 {
    w.group_ride_refusals()
        .filter(|(reason, _)| matches!(*reason, "terrain" | "segment" | "refused"))
        .map(|(_, total)| total)
        .sum()
}

fn in_wood(w: &GameWorld, ids: &[EntityId]) -> usize {
    ids.iter()
        .filter(|&&id| {
            let unit = w.unit(id).unwrap();
            !w.body_position_clear(unit.kind, unit.position)
        })
        .count()
}

/// The world at the march's end, and the refusals counted once it formed.
fn march_beside_a_wood(destination: WorldPosition, xs: std::ops::Range<i32>) -> (GameWorld, u64) {
    let mut w = wide_world();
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
    // A band of wood along one flank of the march: the outer file's slots
    // fall in it, the path and the inner files do not.
    wood(&mut w, xs, 55..60);
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        destination,
        false,
        false,
    )
    .unwrap();
    let moving = |w: &GameWorld| ids.iter().filter(|&&id| w.unit(id).unwrap().moving).count();
    let mut formed = 0;
    for tick in 0..5000 {
        if tick == 300 {
            formed = refused(&w);
        }
        w.advance_movement();
        w.refill_route_budgets();
        if tick % 50 == 0 {
            assert_eq!(in_wood(&w, &ids), 0, "a member was set in the wood");
        }
        if tick > 100 && moving(&w) == 0 {
            break;
        }
    }
    assert_eq!(moving(&w), 0, "the march did not end");
    assert_eq!(in_wood(&w, &ids), 0, "a member was set in the wood");
    (w, formed)
}

#[test]
fn a_formed_rider_on_open_ground_is_never_refused() {
    // The wood lies far from the march: every refusal would be open ground.
    let (w, formed) = march_beside_a_wood(center(230, 52), 240..250);
    let all = w
        .group_ride_refusals()
        .filter(|(_, n)| *n > 0)
        .collect::<Vec<_>>();
    assert_eq!(
        refused(&w),
        formed,
        "a ride on open ground was refused: {all:?}"
    );
}

#[test]
fn a_final_slot_in_a_wood_is_taken_beside_it() {
    let (w, _) = march_beside_a_wood(center(150, 53), 120..160);
    let arrived_in_wood = w
        .group_ride_refusals()
        .find(|(reason, _)| *reason == "terrain")
        .map_or(0, |(_, total)| total);
    assert_eq!(
        arrived_in_wood, 0,
        "a final slot in the wood refused arrival"
    );
}

#[test]
fn a_member_beyond_a_turns_reach_lands_partway_and_the_group_rides_on() {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(1)]);
    let mut ids = (0..12)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(30 + n % 4, 50 + n / 4),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    // One member starts far off its file: no turn's walk reaches its slot.
    let far = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, center(32, 80))
        .unwrap();
    ids.push(far);
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(200, 52),
        false,
        false,
    )
    .unwrap();
    let start = w.unit(far).unwrap().position;
    let moving = |w: &GameWorld| ids.iter().filter(|&&id| w.unit(id).unwrap().moving).count();
    for tick in 0..5000 {
        w.advance_movement();
        w.refill_route_budgets();
        if tick > 100 && moving(&w) == 0 {
            break;
        }
    }
    assert_eq!(moving(&w), 0, "the march did not end");
    assert_eq!(
        refused(&w),
        0,
        "a placement beyond a turn's reach was refused"
    );
    let end = w.unit(far).unwrap().position;
    assert!(
        (end.y - center(0, 52).y).abs() < 6 * 1024 && end.x > start.x + 100 * 1024,
        "the far member did not join its group: {start:?} -> {end:?}"
    );
}

#[test]
fn a_rider_walled_off_from_its_slot_re_forms_with_its_group() {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(1)]);
    let mut ids = (0..12)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(40 + n % 4, 50 + n / 4),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    // A wall of wood between one member and the march: no straight walk
    // leaves where it stands, a way round its end does.
    let walled = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, center(33, 52))
        .unwrap();
    ids.push(walled);
    wood(&mut w, 35..37, 40..66);
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(220, 52),
        false,
        false,
    )
    .unwrap();
    queue_after(&mut w, PlayerId(0), &ids, (220, 52), false);
    // While the group is still on its way, the walled member must have left
    // its side of the wall.
    for _ in 0..5000 {
        w.advance_movement();
        w.refill_route_budgets();
        let front = ids.iter().map(|&id| w.unit(id).unwrap().position.x).max();
        if front.unwrap() > center(160, 0).x {
            break;
        }
    }
    let at = w.unit(walled).unwrap().position;
    assert!(
        at.x > center(37, 0).x,
        "the walled member waited behind the wall: {at:?}"
    );
}
