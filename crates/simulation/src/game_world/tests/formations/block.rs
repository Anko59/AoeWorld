//! PR 6: speed matching, destination admission and parallel determinism.
use super::*;
use aoe_core::Formation;

mod forward;
mod picture;
mod ranks;

#[test]
fn block_front_members_walk_on_the_first_tick_without_assembly() {
    let mut w = wide_world();
    let ids = army(&mut w, 60);
    let before = ids
        .iter()
        .map(|&id| w.unit(id).unwrap().position)
        .collect::<Vec<_>>();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(180, 43),
        false,
        false,
    )
    .unwrap();
    w.advance();
    for (&id, from) in ids.iter().zip(before) {
        assert!(
            w.unit(id).unwrap().position.x > from.x,
            "front member {id:?} waited to assemble"
        );
    }
}

#[test]
fn leaving_the_slowest_member_changes_pace_without_a_movement_credit_burst() {
    let mut w = wide_world();
    let fast = w
        .spawn_kind(PlayerId(0), UnitKind::Scout, center(40, 40))
        .unwrap();
    let slow = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, center(40, 42))
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &[fast, slow],
        Formation::Line,
        center(180, 41),
        false,
        false,
    )
    .unwrap();
    for _ in 0..101 {
        w.advance();
    }
    w.issue_stop(PlayerId(0), slow).unwrap();
    let from = w.formation_anchor(fast).unwrap();
    let (numerator, denominator) = w.movement_speed(UnitKind::Scout, PlayerId(0));
    for _ in 0..denominator {
        w.advance();
    }
    let to = w.formation_anchor(fast).unwrap();
    assert_eq!(to.x - from.x, numerator as i32);
    assert_eq!(to.y, from.y);
    assert_eq!(w.formation(fast), Some(Formation::Line));
    assert_eq!(w.formation(slow), None);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn block_parallel_proposals_replay_identically_on_one_and_four_threads() {
    let mut a = wide_world();
    let mut b = wide_world();
    let spawn = |w: &mut GameWorld| {
        (0..5)
            .map(|group| {
                (0..60)
                    .map(|n| {
                        w.spawn_kind(
                            PlayerId(0),
                            UnitKind::Militia,
                            center(40 + n % 10, 40 + group * 20 + n / 10),
                        )
                        .unwrap()
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let groups = spawn(&mut a);
    assert_eq!(groups, spawn(&mut b));
    for w in [&mut a, &mut b] {
        w.set_fog_disabled(true);
        for (n, ids) in groups.iter().enumerate() {
            w.issue_formation_move(
                PlayerId(0),
                ids,
                Formation::Line,
                center(140, 43 + n as i32 * 20),
                false,
                false,
            )
            .unwrap();
        }
    }
    let one = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let four = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    for _ in 0..2800 {
        one.install(|| a.advance());
        four.install(|| b.advance());
        assert_eq!(a.canonical_hash(), b.canonical_hash());
    }
    for id in groups.into_iter().flatten() {
        assert_eq!(
            a.unit(id).unwrap().position,
            a.formation_destination_slot(id).unwrap()
        );
        assert!(!a.unit(id).unwrap().moving);
    }
}

#[test]
fn blocked_member_routes_out_of_a_west_facing_pocket_and_rejoins() {
    for carrier in [false, true] {
        let mut w = wide_world();
        w.set_fog_disabled(true);
        let first = carrier.then(|| {
            w.spawn_kind(PlayerId(0), UnitKind::Militia, center(40, 60))
                .unwrap()
        });
        let mut ids = army(&mut w, 20);
        let lagger = first.unwrap_or_else(|| {
            w.spawn_kind(PlayerId(0), UnitKind::Militia, center(40, 60))
                .unwrap()
        });
        ids.push(lagger);
        // The only exit is nine tiles west, away from the group's eastbound
        // route. Local forward steering cannot get this member onto that route.
        for area in [
            TileRect::from_xywh(32, 59, 10, 1),
            TileRect::from_xywh(32, 61, 10, 1),
            TileRect::from_xywh(41, 60, 1, 1),
        ] {
            super::super::group_baseline::forest(&mut w, area);
        }
        w.issue_formation_move(
            PlayerId(0),
            &ids,
            Formation::Line,
            center(100, 43),
            false,
            false,
        )
        .unwrap();
        let (mut detached, mut rejoined) = (false, false);
        let (mut held, mut longest) = (0, 0);
        for _ in 0..3500 {
            let before = w.unit(lagger).unwrap().position;
            w.advance();
            // Trees never step aside: it looks for its own way at once.
            let stands = w.unit(lagger).unwrap().position == before;
            held = if stands && !detached { held + 1 } else { 0 };
            longest = longest.max(held);
            assert!(w.formation(lagger).is_some(), "a detour keeps membership");
            if w.is_detached_member(w.lookup[&lagger]) {
                detached = true;
                if carrier {
                    assert_ne!(w.units[w.lookup[&lagger]].formation, Some(lagger));
                }
            } else if detached {
                rejoined = true;
            }
        }
        assert!(longest <= 16, "stood {longest} ticks against the trees");
        assert!(
            detached && rejoined,
            "carrier={carrier} detour={detached} rejoin={rejoined}"
        );
        for id in ids {
            assert_eq!(
                w.unit(id).unwrap().position,
                w.formation_destination_slot(id).unwrap(),
                "carrier={carrier} id={id:?}"
            );
            assert!(!w.unit(id).unwrap().moving);
        }
        assert!(w.route_scheduler_stats().metrics.orders >= 2);
        assert_eq!(w.active_mover_count(), 0);
    }
}

/// #2317: on open ground a block that left its spawn shape behind re-forms
/// within the march and then keeps the chosen formation, never a column.
#[test]
fn a_line_formation_on_open_ground_re_forms_and_keeps_its_shape_on_the_march() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = army(&mut w, 40);
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(160, 45),
        false,
        false,
    )
    .unwrap();
    for tick in 0..2000 {
        w.advance();
        let (files, count) = w.formation_files(ids[0]).unwrap();
        assert_eq!(files, count, "narrowed to files on open ground at {tick}");
        if tick >= 1000 {
            let worst = ids
                .iter()
                .map(|&id| {
                    path_distance(w.unit(id).unwrap().position, w.formation_slot(id).unwrap())
                })
                .max()
                .unwrap();
            assert!(worst <= 2048, "tick {tick}: {worst} subunits off its slot");
        }
    }
}

fn path_distance(a: WorldPosition, b: WorldPosition) -> i64 {
    let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
    (dx * dx + dy * dy).isqrt()
}

/// A soldier shut in on all sides asks for a way of his own now and then, not at every retry
/// tick: there is none, on the march or after it.
#[test]
fn a_shut_in_soldier_does_not_ask_for_a_way_at_every_retry() {
    let mut w = wide_world();
    let mut men = army(&mut w, 20);
    let shut_in = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, center(40, 60))
        .unwrap();
    men.push(shut_in);
    for wall in [
        TileRect::from_xywh(38, 58, 5, 1),
        TileRect::from_xywh(38, 62, 5, 1),
        TileRect::from_xywh(38, 59, 1, 3),
        TileRect::from_xywh(42, 59, 1, 3),
    ] {
        w.insert_building(PlayerId(0), BuildingKind::House, wall, true)
            .unwrap();
    }
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &men,
        Formation::Line,
        center(200, 45),
        false,
        false,
    )
    .unwrap();
    let mut answers = BTreeSet::new();
    let ticks = w.config().ticks(2_400);
    for _ in 0..ticks {
        w.advance();
        answers.extend(w.formation_no_way_until(shut_in).filter(|&until| until > 0));
    }
    assert!(!answers.is_empty(), "he never asked");
    // Six seconds held by the ground, as before, and never sooner after a refusal.
    assert!(answers.len() <= 2_400 / 120, "{} searches", answers.len());
}
