use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn queued_attack_move_leg_keeps_the_units_earlier_move_and_queue() {
    let mut world = world();
    let unit = world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(10, 10))
        .unwrap();
    world.issue_move(unit, at(30, 10)).unwrap();
    world.issue_queued_move(unit, at(30, 30)).unwrap();
    // Shift attack-move for the single selected unit, as the client sends it.
    world.issue_queued_leg(unit, at(10, 30), true).unwrap();
    assert_eq!(
        world.move_waypoints(unit),
        [(at(30, 10), false), (at(30, 30), false), (at(10, 30), true)],
        "A, then B, then attack-move C"
    );
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = super::world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.move_waypoints(unit), world.move_waypoints(unit));
    for _ in 0..3000 {
        world.advance();
    }
    assert_eq!(world.unit(unit).unwrap().position, at(10, 30));
}

#[test]
fn a_patrol_turns_back_although_friends_rest_at_its_far_point() {
    let mut world = world();
    let guard = world
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(10, 10))
        .unwrap();
    for (x, y) in [(30, 10), (29, 10), (31, 10), (30, 9), (30, 11)] {
        world
            .spawn_kind(PlayerId(0), UnitKind::Militia, at(x, y))
            .unwrap();
    }
    world.issue_patrol(PlayerId(0), guard, at(30, 10)).unwrap();
    let (mut arrived, mut returned) = (false, false);
    for _ in 0..3000 {
        world.advance();
        let x = world.unit(guard).unwrap().position.x;
        arrived |= x >= at(27, 10).x;
        returned |= arrived && x <= at(12, 10).x;
    }
    assert!(arrived, "fixture: the guard reaches the crowd");
    assert!(returned, "the patrol goes on");
}
