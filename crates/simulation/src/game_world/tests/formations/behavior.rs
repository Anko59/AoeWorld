use super::*;
use aoe_core::Formation;

#[test]
fn formations_squeeze_through_a_one_tile_gap_then_reform() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = army(&mut w, 20);
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for y in 0..100 {
            if y != 50 {
                overlay
                    .insert_starting_resource(
                        generator,
                        aoe_map::ResourceNode::starting(
                            TileCoord::new(65, y),
                            aoe_map::ResourceKind::Wood,
                        )
                        .unwrap(),
                    )
                    .unwrap();
            }
        }
    }
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(90, 50),
        false,
        false,
    )
    .unwrap();
    for _ in 0..3000 {
        w.advance();
        for &id in &ids {
            let tile = w.unit(id).unwrap().position.tile_floor();
            assert!(tile.x != 65 || tile.y == 50, "crossed wall: {tile:?}");
        }
    }
    for &id in &ids {
        assert_eq!(
            w.unit(id).unwrap().position,
            w.formation_slot(id).unwrap(),
            "{id:?} anchor={:?}",
            w.formation_anchor(ids[0])
        );
        assert!(w.unit(id).unwrap().position.x > 65 * 1024);
    }
    assert_eq!(w.route_scheduler_stats().metrics.orders, 1);
}

#[test]
fn formations_queue_turns_and_replay_in_canonical_member_order() {
    let mut a = wide_world();
    let mut b = wide_world();
    let ids = army(&mut a, 10);
    let mut reversed = army(&mut b, 10);
    reversed.reverse();
    for (w, group) in [(&mut a, &ids), (&mut b, &reversed)] {
        w.issue_formation_move(
            PlayerId(0),
            group,
            Formation::Box,
            center(65, 45),
            false,
            false,
        )
        .unwrap();
        w.issue_formation_move(
            PlayerId(0),
            group,
            Formation::Box,
            center(65, 65),
            true,
            false,
        )
        .unwrap();
        assert_eq!(
            w.move_destinations(ids[1]),
            vec![center(65, 45), center(65, 65)]
        );
    }
    for _ in 0..2400 {
        a.advance();
        b.advance();
        assert_eq!(a.canonical_hash(), b.canonical_hash());
    }
    assert_eq!(a.formation_anchor(ids[0]), Some(center(65, 65)));
    assert!(a.move_destinations(ids[1]).is_empty());
    assert_eq!(a.route_scheduler_stats().metrics.orders, 2);
}

#[test]
fn formations_reject_invalid_groups_atomically_and_release_only_the_attacker() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = army(&mut w, 4);
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, center(50, 40))
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Flank,
        center(80, 40),
        false,
        false,
    )
    .unwrap();
    for invalid in [vec![], vec![ids[0], ids[0]], vec![ids[0], enemy]] {
        let before = w.canonical_hash();
        assert!(
            w.issue_formation_move(
                PlayerId(0),
                &invalid,
                Formation::Box,
                center(80, 40),
                false,
                false
            )
            .is_err()
        );
        assert_eq!(before, w.canonical_hash());
    }
    w.issue_attack(PlayerId(0), ids[1], enemy).unwrap();
    // Only the attacker leaves; the other three keep marching in their group.
    assert!(w.formation(ids[1]).is_none());
    assert!(
        [ids[0], ids[2], ids[3]]
            .iter()
            .all(|&id| w.formation(id) == Some(Formation::Flank))
    );
    assert_eq!(w.unit(ids[1]).unwrap().attack_target, Some(enemy));
    assert_eq!(w.route_accounting_error(), None);
}

#[test]
fn formations_attack_move_engages_visible_enemies_member_by_member_and_stops_release_the_group_unit_by_unit()
 {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = army(&mut w, 4);
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, center(55, 40))
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(80, 40),
        false,
        true,
    )
    .unwrap();
    let mut first_hit = None;
    for tick in 1..=500 {
        w.advance();
        if first_hit.is_none() && w.unit(enemy).is_none_or(|u| u.hp < u.max_hp) {
            let left = ids.iter().filter(|&&id| w.formation(id).is_none()).count();
            first_hit = Some((tick, left));
        }
    }
    // Contact is per member: all four came to see the lone enemy and left the
    // group to fight it (PR 10's legal early blow is tick 246, was 262; members look within their
    // own 4-tile sight, not a 13x13-tile window, which struck at tick 275). Once it died each one marched on again, as
    // a group of one with the same attack-move order and its own slot.
    // The lone enemy stands idle and looks once a second (#1026): 248.
    assert_eq!(first_hit, Some((248, 4)));
    assert!(w.unit(enemy).is_none_or(|u| u.hp == 0));
    assert!(
        ids.iter()
            .all(|&id| { w.formation(id) == Some(Formation::Line) && w.unit(id).unwrap().moving })
    );
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Box,
        center(80, 40),
        false,
        false,
    )
    .unwrap();
    // A stop releases only that unit; the rest of the group keeps marching.
    w.issue_stop(PlayerId(0), ids[0]).unwrap();
    assert!(w.formation(ids[0]).is_none());
    assert!(
        ids[1..]
            .iter()
            .all(|&id| w.formation(id) == Some(Formation::Box))
    );
    for &id in &ids[1..] {
        w.issue_stop(PlayerId(0), id).unwrap();
    }
    assert!(ids.iter().all(|&id| w.formation(id).is_none()));
    assert_eq!(w.route_scheduler_stats().planners, 0);
}

#[test]
fn large_bodies_finish_a_diagonal_formation_without_rounding_into_each_other() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = [
        w.spawn_kind(PlayerId(0), UnitKind::Mangonel, center(40, 40))
            .unwrap(),
        w.spawn_kind(PlayerId(0), UnitKind::Mangonel, center(40, 42))
            .unwrap(),
    ];
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(52, 52),
        false,
        false,
    )
    .unwrap();
    let mut previous = ids.map(|id| w.unit(id).unwrap().position);
    let mut stalled = [0; 2];
    for tick in 0..1600 {
        w.advance();
        for (n, &id) in ids.iter().enumerate() {
            let at = w.unit(id).unwrap().position;
            if at != previous[n] || Some(at) == w.formation_slot(id) {
                stalled[n] = 0;
            } else {
                stalled[n] += 1;
            }
            assert!(
                stalled[n] <= 240,
                "siege member {id:?} stalled at tick {tick}"
            );
            previous[n] = at;
        }
        let a = w.unit(ids[0]).unwrap().position;
        let b = w.unit(ids[1]).unwrap().position;
        assert!(i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2) >= 1024_i64.pow(2));
    }
    for id in ids {
        assert_eq!(w.unit(id).unwrap().position, w.formation_slot(id).unwrap());
        assert!(!w.unit(id).unwrap().moving);
    }
}

#[test]
fn only_an_order_taken_changes_the_tick_of_a_soldiers_last_order() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = army(&mut w, 10);
    let send = |w: &mut GameWorld, x: i32, queued: bool| {
        w.issue_formation_move(
            PlayerId(0),
            &ids,
            Formation::Line,
            center(x, 50),
            queued,
            false,
        )
        .unwrap();
        w.tick().0
    };
    let last = |w: &GameWorld| {
        ids.iter()
            .map(|&id| w.last_order_tick(id))
            .collect::<Vec<_>>()
    };
    assert_eq!(last(&w), [None; 10]);
    let first = send(&mut w, 60, false);
    send(&mut w, 70, true);
    for _ in 0..1500 {
        w.advance();
        assert_eq!(last(&w), [Some(first); 10], "tick {:?}", w.tick());
    }
    let place = w.formation_destination_slot(ids[0]).unwrap();
    assert!(place.x > 65 * 1024, "the queued leg was walked: {place:?}");
    let second = send(&mut w, 73, false);
    assert!(second > first);
    assert_eq!(last(&w), [Some(second); 10]);
}
