use super::*;

#[test]
fn a_static_corner_sweep_rejects_a_chord_with_two_clear_endpoints() {
    let mut w = world();
    w.economy.blocked_tiles.insert(TileCoord::new(39, 40));
    let corner = WorldPosition::new(40 * 1024, 40 * 1024);
    let from = WorldPosition::new(corner.x + 20, corner.y - 287);
    let to = WorldPosition::new(corner.x + 256, corner.y);
    let id = w.spawn_kind(PlayerId(0), UnitKind::Scout, from).unwrap();
    let i = w.lookup[&id];
    assert!(w.body_position_clear(UnitKind::Scout, from));
    assert!(w.body_position_clear(UnitKind::Scout, to));
    assert!(!w.local_unit_step_clear(i, from, to));
    w.issue_task_move(id, to).unwrap();
    for _ in 0..300 {
        w.advance();
    }
    assert_eq!(w.unit(id).unwrap().position, to);
}

#[test]
fn a_local_detour_rejoins_a_long_segment_without_losing_its_endpoint() {
    let mut w = world();
    let id = w.spawn_villager(PlayerId(0), at(40, 40)).unwrap();
    w.spawn_villager(PlayerId(0), at(41, 40)).unwrap();
    let goal = at(50, 40);
    w.issue_move_waypoints(id, &[goal]).unwrap();
    let i = w.lookup[&id];
    let mut order = w.units[i].order.unwrap();
    assert!(w.refine_unit_route(i, &mut order, &mut false, None));
    assert_eq!(w.units[i].route.back(), Some(&goal));
    assert!(distance(order.waypoint, w.unit(id).unwrap().position) <= 1536 * 1536);
    w.units[i].order = Some(order);
    for _ in 0..400 {
        w.advance();
    }
    assert_eq!(w.unit(id).unwrap().position, goal);
}
