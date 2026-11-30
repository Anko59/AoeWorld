use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn queued_general_retreat_keeps_the_unfinished_player_leg() {
    check_general_retreat_queue(18);
}

fn check_general_retreat_queue(enemy_x: i32) {
    let mut world = world();
    world.set_fog_disabled(true);
    world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(10, 11))
        .unwrap();
    let general = world
        .spawn_kind(PlayerId(0), UnitKind::General, at(10, 10))
        .unwrap();
    world.issue_move(general, at(30, 10)).unwrap();
    world.issue_queued_move(general, at(30, 30)).unwrap();
    for _ in 0..20 {
        world.advance();
    }
    // Wound the commander so a visible enemy forces a temporary retreat home.
    // Enemies never attack, so survival cannot mask queue behavior.
    let index = world.lookup[&general];
    world.units[index].state.hp = 1;
    for n in 0..8 {
        let enemy = world
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(enemy_x, 10 + n))
            .unwrap();
        world
            .issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
            .unwrap();
    }
    let mut retreated = false;
    for _ in 0..120 {
        world.advance();
        retreated |=
            world.general_status(general).unwrap().state == crate::GeneralState::Retreating;
    }
    assert!(retreated);
    assert_eq!(
        world.economy.generals.armies[&general].destination,
        Some(at(30, 10))
    );
    assert_eq!(
        world
            .move_queues
            .get(&general)
            .and_then(|q| q.pending.front())
            .map(|marker| marker.leg()),
        Some((at(30, 30), false))
    );
    // A save at retreat home contains that temporary settled formation.
    // Its completion on the first resumed tick must not skip the march leg.
    let snapshot = world.snapshot([0; 32]).unwrap();
    let record = snapshot
        .units
        .iter()
        .find(|r| r.unit.id == general)
        .unwrap();
    assert_eq!(record.queue, [(at(30, 30), false)]);
    let mut restored = super::world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(
        restored
            .move_queues
            .get(&general)
            .and_then(|q| q.pending.front())
            .map(|marker| marker.leg()),
        Some((at(30, 30), false)),
        "resume must restore FIFO before ticking: move={:?}, attack={:?}",
        record.move_to,
        record.unit.attack_target
    );
    restored.advance();
    assert_eq!(
        restored.economy.generals.armies[&general].destination,
        Some(at(30, 10))
    );
    assert_eq!(
        restored
            .move_queues
            .get(&general)
            .and_then(|q| q.pending.front())
            .map(|marker| marker.leg()),
        Some((at(30, 30), false))
    );
}

#[test]
fn a_queued_owner_order_survives_detaching_one_soldier_from_a_general_formation() {
    let mut world = world();
    let soldier = world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(10, 11))
        .unwrap();
    world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(11, 11))
        .unwrap();
    let general = world
        .spawn_kind(PlayerId(0), UnitKind::General, at(10, 10))
        .unwrap();
    world.issue_move(general, at(30, 10)).unwrap();
    for _ in 0..20 {
        world.advance();
    }
    assert!(world.formation(soldier).is_some());
    world.issue_queued_move(soldier, at(30, 30)).unwrap();
    world.general_player_order(PlayerId(0), &[soldier], None);
    // Finish both the existing formation leg and the owner's next leg at
    // infantry speed (their combined route is longer than 1,000 ticks).
    for _ in 0..2000 {
        world.advance();
    }
    assert_eq!(world.general_controller(soldier), None);
    assert_eq!(
        world.unit(soldier).unwrap().position,
        at(30, 30),
        "re-forming the remaining army must not cancel the owner's queued order"
    );
}

#[test]
fn a_saved_detached_soldier_keeps_his_queued_owner_destination() {
    let mut world = world();
    let soldier = world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(10, 11))
        .unwrap();
    world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(11, 11))
        .unwrap();
    let general = world
        .spawn_kind(PlayerId(0), UnitKind::General, at(10, 10))
        .unwrap();
    world.issue_move(general, at(30, 10)).unwrap();
    for _ in 0..20 {
        world.advance();
    }
    world.issue_queued_move(soldier, at(30, 30)).unwrap();
    world.general_player_order(PlayerId(0), &[soldier], None);
    assert!(world.formation(soldier).is_some());
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = super::world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.general_controller(soldier), None);
    assert_eq!(
        restored.move_destinations(soldier).last(),
        Some(&at(30, 30))
    );
    for _ in 0..2000 {
        restored.advance();
    }
    assert_eq!(restored.unit(soldier).unwrap().position, at(30, 30));
}

#[test]
fn mixed_general_formation_and_scalar_queues_share_one_atomic_destination_limit() {
    for formation_first in [false, true] {
        let mut world = world();
        let general = world
            .spawn_kind(PlayerId(0), UnitKind::General, at(10, 10))
            .unwrap();
        if formation_first {
            for n in 0..aoe_core::MAX_MOVE_DESTINATIONS {
                world
                    .issue_formation_move(
                        PlayerId(0),
                        &[general],
                        aoe_core::Formation::Line,
                        at(30 + n as i32, 10),
                        n > 0,
                        false,
                    )
                    .unwrap();
            }
        } else {
            world.issue_move(general, at(30, 10)).unwrap();
            for n in 1..aoe_core::MAX_MOVE_DESTINATIONS {
                world
                    .issue_queued_move(general, at(30 + n as i32, 10))
                    .unwrap();
            }
            // The General converts the current leg to his own singleton
            // formation while retaining all fifteen later player legs.
            for _ in 0..10 {
                world.advance();
            }
            assert!(world.formation(general).is_some());
        }
        assert_eq!(
            world.move_destinations(general).len(),
            aoe_core::MAX_MOVE_DESTINATIONS
        );
        let before = world.canonical_hash();
        let result = if formation_first {
            world.issue_queued_move(general, at(60, 10)).map(|_| ())
        } else {
            world.issue_formation_move(
                PlayerId(0),
                &[general],
                aoe_core::Formation::Line,
                at(60, 10),
                true,
                false,
            )
        };
        assert!(
            result.is_err(),
            "both append paths must count every pending destination"
        );
        assert_eq!(
            world.canonical_hash(),
            before,
            "an overfull queue is refused atomically"
        );
        assert_eq!(
            world.move_destinations(general).len(),
            aoe_core::MAX_MOVE_DESTINATIONS
        );
    }
}

#[test]
fn queued_moves_are_bounded_refused_atomically_and_cancelled_by_replacement_or_stop() {
    let mut world = world();
    let id = world.spawn_unit(PlayerId(0), at(10, 10)).unwrap();
    world.issue_queued_move(id, at(14, 10)).unwrap();
    for n in 1..aoe_core::MAX_MOVE_DESTINATIONS {
        world.issue_queued_move(id, at(14 + n as i32, 10)).unwrap();
    }
    let before = world.canonical_hash();
    assert!(world.issue_queued_move(id, at(50, 10)).is_err());
    assert_eq!(world.canonical_hash(), before);
    assert!(
        world
            .issue_queued_move(id, WorldPosition::new(-10, 0))
            .is_err()
    );
    assert_eq!(world.canonical_hash(), before);
    world.issue_move(id, at(10, 14)).unwrap();
    assert!(world.move_destinations(id).is_empty());
    world.issue_queued_move(id, at(20, 14)).unwrap();
    world.issue_stop(PlayerId(0), id).unwrap();
    assert!(world.move_destinations(id).is_empty());
    world.advance();
    assert!(!world.unit(id).unwrap().moving);
}
