use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn a_saved_soldier_completes_his_queued_order_then_returns_to_command() {
    let mut world = world();
    let soldier = world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(10, 11))
        .unwrap();
    world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(11, 11))
        .unwrap();
    let captain = world
        .spawn_kind(PlayerId(0), UnitKind::Captain, at(10, 10))
        .unwrap();
    world.issue_move(captain, at(30, 10)).unwrap();
    for _ in 0..20 {
        world.advance();
    }
    world.issue_queued_move(soldier, at(30, 30)).unwrap();
    world.captain_player_order(PlayerId(0), &[soldier], None);
    assert!(world.formation(soldier).is_some());
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = super::world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.captain_controller(soldier), None);
    assert_eq!(
        restored.move_destinations(soldier).last(),
        Some(&at(30, 30))
    );
    let mut reached = false;
    for _ in 0..2000 {
        restored.advance();
        reached |= restored.unit(soldier).unwrap().position == at(30, 30);
        if restored.captain_controller(soldier).is_some() {
            assert!(
                reached,
                "the owner has priority through the last queued leg"
            );
            break;
        }
    }
    assert!(reached);
    assert_eq!(restored.captain_controller(soldier), Some(captain));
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
