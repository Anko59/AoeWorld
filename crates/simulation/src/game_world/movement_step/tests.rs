use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

#[test]
fn a_scalar_mover_recovers_a_refined_chord_at_a_diagonal_bridge() {
    let mut w = crate::game_world::terrain_fixtures::build("quality-march").world;
    for id in w.units().map(|u| u.id).collect::<Vec<_>>() {
        w.remove_unit(id);
    }
    w.config.tick_hz = 20;
    w.set_fog_disabled(true);
    let from = WorldPosition::new(458240, 109056);
    let id = w.spawn_villager(PlayerId(0), from).unwrap();
    let destination = WorldPosition::from_tile_center(TileCoord::new(610, 110)).unwrap();
    w.issue_move(id, destination).unwrap();
    let index = w.lookup[&id];
    // Observed after local traffic refinement on the quality march: the
    // endpoint is near the deck, but this chord cuts its raster staircase.
    let mut order = w.units[index].order.unwrap();
    order.origin = from;
    order.waypoint = WorldPosition::new(460288, 110080);
    order.segment_length = crate::game_path::segment_length(2048, 1024);
    order.travelled = 0;
    w.clear_planner(index);
    w.units[index].route.clear();
    w.units[index].state.moving = true;
    w.units[index].state.planning = false;
    w.units[index].order = Some(order);
    let (speed, denominator) = w.movement_speed(crate::UnitKind::Villager, PlayerId(0));
    let bound = speed.div_ceil(denominator) as i64 + 2;
    let mut previous = from;
    let mut max_x = from.x;
    let mut saw_replan = false;
    for _ in 0..800 {
        w.advance();
        assert_eq!(
            w.movement_failure(id),
            None,
            "{}",
            w.formation_member_status(id)
        );
        let at = w.unit(id).unwrap().position;
        assert!(
            i64::from(at.x - previous.x).pow(2) + i64::from(at.y - previous.y).pow(2)
                <= bound.pow(2)
        );
        if !saw_replan && w.unit(id).unwrap().planning {
            saw_replan = true;
            assert_eq!(
                (at.x.rem_euclid(1024), at.y.rem_euclid(1024)),
                (512, 512),
                "restore a legal graph centre before replanning: {at:?}"
            );
        }
        max_x = max_x.max(at.x);
        previous = at;
    }
    assert!(saw_replan, "exercise a refused chord and graph recovery");
    assert!(
        max_x > 455 * 1024,
        "mover cycles at the bridge: {}",
        w.formation_member_status(id)
    );
}

#[test]
fn a_waiting_formation_does_not_reverse_an_available_passing_lane() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(0)).unwrap()).unwrap();
    let from = WorldPosition::from_tile_center(TileCoord::new(50, 50)).unwrap();
    let mover = world
        .spawn_kind(PlayerId(0), crate::UnitKind::Militia, from)
        .unwrap();
    // The enemy body vetoes a direct/diagonal step, while either lateral
    // lane stays open. Friendly squeeze cannot change that fixed geometry.
    world
        .spawn_kind(
            PlayerId(1),
            crate::UnitKind::Militia,
            WorldPosition::new(from.x + 430, from.y),
        )
        .unwrap();
    let goal = WorldPosition::new(from.x + 40 * 1024, from.y);
    world
        .issue_formation_move(
            PlayerId(0),
            &[mover],
            aoe_core::Formation::Line,
            goal,
            false,
            false,
        )
        .unwrap();
    let index = world.lookup[&mover];
    let proposed = WorldPosition::new(from.x + 50, from.y);
    world.record_obstruction_towards(index, goal);
    let first = world.avoid_unplanned(index, proposed);
    assert!(
        first.y > from.y,
        "an available passing lane is required: {first:?}"
    );
    // The actor can remain queued while other traffic crosses. Waiting must
    // not itself change a safe choice into a step back across that traffic.
    for tick in 1..=60 {
        world.tick.0 = tick;
        world.record_obstruction_towards(index, goal);
    }
    let later = world.avoid_unplanned(index, proposed);
    assert_eq!(
        later, first,
        "unchanged traffic must retain the passing lane"
    );
}

#[test]
fn a_blocked_scout_escapes_a_fractional_parking_wedge_without_new_overlap() {
    use crate::UnitKind;
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(0)).unwrap()).unwrap();
    let from = WorldPosition::new(44556, 44504);
    let id = w.spawn_kind(PlayerId(0), UnitKind::Scout, from).unwrap();
    let others: Vec<_> = [
        (UnitKind::Archer, WorldPosition::new(44680, 44704)),
        (UnitKind::Villager, WorldPosition::new(44616, 44299)),
        (UnitKind::Scout, WorldPosition::new(44386, 44271)),
    ]
    .into_iter()
    .map(|(kind, at)| w.spawn_kind(PlayerId(0), kind, at).unwrap())
    .collect();
    let index = w.lookup[&id];
    let goal = WorldPosition::new(60000, 60000);
    w.issue_move(id, goal).unwrap();
    for _ in 0..40 {
        w.tick.0 += 1;
        w.record_obstruction_towards(index, goal);
    }
    let next = w.avoid_unplanned(index, WorldPosition::new(from.x + 54, from.y + 55));
    assert_ne!(next, from, "there is a body-clear southwest escape");
    let distance = |a: WorldPosition, b: WorldPosition| {
        i64::from(a.x - b.x).pow(2) + i64::from(a.y - b.y).pow(2)
    };
    assert!(
        distance(from, next) <= 78 * 78,
        "only this tick's movement credit"
    );
    for other in others {
        let other = w.unit(other).unwrap();
        let hard = collision::hard_distance(w.unit(id).as_ref().unwrap(), &other);
        let before = distance(from, other.position);
        assert!(
            distance(next, other.position) >= before.min(hard * hard),
            "no new penetration: {other:?}"
        );
    }
}
