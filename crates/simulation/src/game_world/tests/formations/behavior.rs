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
}
