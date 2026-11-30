use super::*;
use aoe_core::Formation;

#[test]
fn formations_attack_move_does_not_hide_an_enemy_behind_a_dense_own_army() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = (0..200)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(40 + n % 10, 40 + (n / 10) % 10),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    let enemy = w.spawn_unit(PlayerId(1), center(45, 45)).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Box,
        center(180, 50),
        false,
        true,
    )
    .unwrap();
    for _ in 0..16 {
        w.advance();
    }
    // Enemy discovery is not starved by the own units around it: within 16
    // ticks the group's looks sent eight melee members to it, the spots around
    // one man, counted over every attacker so a second look adds none, and
    // eight more marchers struck it because it stood inside their own reach
    // (each marcher checks its reach on its own turn, reading the whole
    // bucket, no longer 128 seekers per tick and 128 entries per bucket); the
    // other 184 still march. (Before each member broke off for
    // any enemy in a 13x13-tile window: 88 stood around the one enemy, most of
    // them unable to reach it.)
    let fighters = ids
        .iter()
        .filter(|&&id| w.unit(id).unwrap().attack_target == Some(enemy))
        .count();
    let left = ids.iter().filter(|&&id| w.formation(id).is_none()).count();
    assert_eq!((fighters, left), (16, 16));
}

#[test]
fn formations_attack_move_engages_visible_buildings() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = army(&mut w, 4);
    let building = w
        .insert_building(
            PlayerId(1),
            BuildingKind::House,
            TileRect::from_xywh(46, 40, 2, 2),
            true,
        )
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
    for _ in 0..16 {
        w.advance();
    }
    // Three of the four see the house (militia sight is 4 tiles) and attack
    // it; the fourth keeps marching in the group.
    let fighters = ids
        .iter()
        .filter(|&&id| w.unit(id).unwrap().attack_target == Some(building))
        .count();
    let left = ids.iter().filter(|&&id| w.formation(id).is_none()).count();
    assert_eq!((fighters, left), (3, 3));
}

#[test]
fn formations_change_shape_immediately_without_replacing_the_route_or_queue() {
    let mut w = wide_world();
    let ids = army(&mut w, 10);
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(100, 40),
        false,
        false,
    )
    .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(100, 70),
        true,
        false,
    )
    .unwrap();
    let markers = w.move_destinations(ids[0]);
    let requests = w.route_scheduler_stats().metrics.orders;
    w.issue_formation(PlayerId(0), &ids, Formation::Box)
        .unwrap();
    assert_eq!(w.formation(ids[0]), Some(Formation::Box));
    assert_eq!(w.move_destinations(ids[1]), markers);
    assert_eq!(w.route_scheduler_stats().metrics.orders, requests);
    w.issue_stop(PlayerId(0), ids[0]).unwrap();
    w.issue_formation(PlayerId(0), &ids, Formation::Flank)
        .unwrap();
    for _ in 0..500 {
        w.advance();
    }
    assert_eq!(w.formation(ids[1]), Some(Formation::Flank));
    assert!(ids.iter().all(|&id| !w.unit(id).unwrap().moving));
}

#[test]
fn formations_batch_sight_once_per_tick_and_match_sequential_visibility() {
    let mut w = wide_world();
    let mut shadow = wide_world();
    let ids = army(&mut w, 20);
    assert_eq!(ids, army(&mut shadow, 20));
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(90, 50),
        false,
        false,
    )
    .unwrap();
    for tick in 0..800 {
        let before = w.vision_batch_applications();
        w.advance();
        assert_eq!(
            w.vision_batch_applications() - before,
            1,
            "all movement observers must share the tick's batch, tick {tick}"
        );
        for &id in &ids {
            let position = w.unit(id).unwrap().position;
            shadow.units[shadow.lookup[&id]].state.position = position;
            shadow.update_unit_vision(id);
        }
        if tick % 8 == 0 {
            let rect = TileRect::from_xywh(30, 25, 70, 40);
            assert_eq!(
                w.visibility_tiles(PlayerId(0), rect),
                shadow.visibility_tiles(PlayerId(0), rect)
            );
        }
    }
}

#[test]
fn formations_crossing_tiles_do_no_idle_separation_index_work() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = army(&mut w, 200);
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(180, 60),
        false,
        false,
    )
    .unwrap();
    let before = w.idle_spacing.adjacent_visits;
    for _ in 0..800 {
        w.advance();
        assert_eq!(
            w.idle_spacing.adjacent_visits, before,
            "formation movers must not insert/remove themselves in the idle index"
        );
    }
}

#[test]
fn formations_queued_combat_mode_changes_the_replay_state() {
    let mut a = wide_world();
    let mut b = wide_world();
    let ids = army(&mut a, 4);
    assert_eq!(ids, army(&mut b, 4));
    for (w, attack_move) in [(&mut a, false), (&mut b, true)] {
        w.issue_formation_move(
            PlayerId(0),
            &ids,
            Formation::Line,
            center(48, 40),
            false,
            false,
        )
        .unwrap();
        w.issue_formation_move(
            PlayerId(0),
            &ids,
            Formation::Line,
            center(80, 40),
            true,
            attack_move,
        )
        .unwrap();
    }
    assert_eq!(a.unit(ids[0]), b.unit(ids[0]));
    assert_ne!(a.canonical_hash(), b.canonical_hash());
}
