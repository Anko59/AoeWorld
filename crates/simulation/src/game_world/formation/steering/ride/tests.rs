use super::*;

/// Give the walker one verified straight leg, as on generated ground.
/// The empty terrain fixture otherwise issues one tile at a time.
fn almost_due() -> (GameWorld, EntityId, WorldPosition) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let seat = PlayerId(1);
    w.set_human_seats(&[seat]);
    let start = WorldPosition::new(60 * 1024, 60 * 1024);
    let goal = WorldPosition::new(160 * 1024, start.y);
    let id = w.spawn_kind(seat, UnitKind::Militia, start).unwrap();
    w.issue_move(id, goal).unwrap();
    let i = w.lookup[&id];
    let order = w.units[i].order.as_mut().unwrap();
    order.waypoint = goal;
    order.segment_length = (goal.x - start.x) as u32;
    w.advance();
    // A new order makes a real first move on the ordinary riding clock.
    let first = w.config.ticks(RIDE_TICKS);
    assert_eq!(w.rides.wake_of(id), Some(first));
    for _ in 1..first {
        w.advance();
    }
    assert_eq!(w.unit(id).unwrap().position, start);
    w.advance();
    let (speed, per) = w.movement_speed(UnitKind::Militia, seat);
    let first_at = WorldPosition::new(start.x + (first * speed / per) as i32, start.y);
    assert!(first_at.x > start.x);
    assert_eq!(w.unit(id).unwrap().position, first_at);
    // The following, long interval still pays all elapsed travel exactly once.
    let due = w.rides.wake_of(id).unwrap();
    let turn = w.config.ticks(LONG_RIDE_TICKS);
    assert_eq!(due, first + turn);
    for _ in 1..turn - 1 {
        w.advance();
    }
    assert_eq!(w.tick.0 + 1, due);
    assert_eq!(w.unit(id).unwrap().position, first_at);
    let dx = ((due - 1) * speed / per) as i32;
    assert!(dx > 1024);
    (w, id, WorldPosition::new(start.x + dx, start.y))
}

#[test]
fn the_returning_camera_finds_a_lone_rider_at_its_earned_position() {
    let (mut w, id, at) = almost_due();
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(1),
        region: TileRect::from_xywh(50, 50, 40, 40),
        unit_zoom: true,
    }]);
    assert_eq!(w.unit(id).unwrap().position, at);
    assert!(!w.rides.riding(id));
    assert!(w.active_movers.contains(id));
    w.advance();
    let next = w.unit(id).unwrap().position;
    assert!(next.x > at.x && next.x - at.x < 1024);
}

#[test]
fn replacing_a_lone_riders_order_starts_from_the_earned_position() {
    let (mut w, id, at) = almost_due();
    w.issue_move(id, WorldPosition::new(at.x, 120 * 1024))
        .unwrap();
    assert_eq!(w.unit(id).unwrap().position, at);
    assert_eq!(w.units[w.lookup[&id]].order.unwrap().origin, at);
    assert!(!w.rides.riding(id));
}

#[test]
fn stopping_a_lone_rider_pays_the_old_order_exactly_once() {
    let (mut w, id, at) = almost_due();
    w.issue_stop(PlayerId(1), id).unwrap();
    assert_eq!(w.unit(id).unwrap().position, at);
    assert!(!w.rides.riding(id));
    for _ in 0..10 {
        w.advance();
    }
    assert_eq!(w.unit(id).unwrap().position, at);
}
