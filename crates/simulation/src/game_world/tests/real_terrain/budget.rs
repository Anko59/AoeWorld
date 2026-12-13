use super::*;

#[test]
fn occupied_waypoint_waits_from_actual_body_without_banking_progress() {
    let mut w = super::super::far_orders::wide_world();
    w.set_fog_disabled(true);
    let waypoint = center(31, 30);
    let from = WorldPosition::new(waypoint.x - 411, waypoint.y);
    let id = w.spawn_kind(PlayerId(0), UnitKind::Archer, from).unwrap();
    w.spawn_kind(PlayerId(0), UnitKind::Archer, waypoint)
        .unwrap();
    w.issue_move(id, center(45, 30)).unwrap();
    let index = w.lookup[&id];
    w.clear_planner(index);
    w.units[index].route.clear();
    w.units[index].order = Some(MovementOrder {
        origin: from,
        waypoint,
        destination: center(45, 30),
        target_tile: TileCoord::new(45, 30),
        segment_length: 411,
        travelled: 0,
        speed_carry: 0,
    });
    // Other movers can consume the four refinements. This actor must retain
    // a coherent body/order pair while awaiting the fair route scheduler.
    w.local_refinement_left = 0;
    w.advance_movement();
    let order = w.movement_order(id).unwrap();
    assert!(w.unit(id).unwrap().planning);
    assert_eq!(order.origin, w.unit(id).unwrap().position);
    assert_eq!(order.waypoint, order.origin);
    assert_eq!(order.travelled, 0);
    let before = w.unit(id).unwrap().position;
    w.refill_route_budgets();
    w.advance_movement();
    let after = w.unit(id).unwrap().position;
    let (speed, denominator) = w.movement_speed(UnitKind::Archer, PlayerId(0));
    let moved =
        (i64::from(after.x - before.x).pow(2) + i64::from(after.y - before.y).pow(2)).isqrt();
    eprintln!(
        "occupied waypoint: second tick moved={moved}, speed limit={}",
        speed.div_ceil(denominator)
    );
    assert!(moved > 0, "the deferred mover must resume");
    assert!(moved <= speed.div_ceil(denominator) as i64 + 2);
    let goals = [(id, center(45, 30))];
    let ideal = reference_ticks(&w, &goals);
    let result = measure(&mut w, &goals, 500, ideal);
    eprintln!("real-terrain occupied-waypoint-recovery {result:?}");
    result.assert_works(1);
}

/// A mover one tile short of a leg's last waypoint, which another body holds.
fn leg_ending_on_an_occupied_tile() -> (GameWorld, EntityId, WorldPosition) {
    let mut w = super::super::far_orders::wide_world();
    w.set_fog_disabled(true);
    // The blocker stands just inside its tile; the mover, in the tile before it,
    // is already close enough that its next step is refused.
    let waypoint = WorldPosition::new(31 * 1024 + 20, center(30, 30).y);
    let from = WorldPosition::new(waypoint.x - 411, waypoint.y);
    let id = w.spawn_kind(PlayerId(0), UnitKind::Archer, from).unwrap();
    w.spawn_kind(PlayerId(0), UnitKind::Archer, waypoint)
        .unwrap();
    // A later tick, so a restarted wait differs from the one it replaces.
    for _ in 0..5 {
        w.advance_movement();
    }
    w.issue_move(id, center(45, 30)).unwrap();
    let index = w.lookup[&id];
    w.clear_planner(index);
    w.units[index].route.clear();
    w.units[index].state.planning = false;
    w.units[index].order = Some(MovementOrder {
        origin: from,
        waypoint,
        destination: center(45, 30),
        target_tile: TileCoord::new(45, 30),
        segment_length: 411,
        travelled: 0,
        speed_carry: 0,
    });
    w.local_refinement_left = 0;
    (w, id, waypoint)
}

/// #1937: a leg's last waypoint held by a body one tile ahead was skipped by
/// searching again from the mover's own tile, which finds the same leg and
/// skips it again, every few ticks, for ever. The skipped waypoint counts as
/// passed instead: the next leg is searched from it.
#[test]
fn occupied_last_waypoint_of_a_leg_is_passed_not_searched_again() {
    let (mut w, id, waypoint) = leg_ending_on_an_occupied_tile();
    w.advance_movement();
    let order = w.movement_order(id).unwrap();
    assert!(w.unit(id).unwrap().planning);
    assert_eq!(
        order.waypoint, waypoint,
        "the skipped waypoint is where the next leg starts"
    );
    for _ in 0..40 {
        w.refill_route_budgets();
        w.advance_movement();
    }
    let at = w.unit(id).unwrap().position;
    assert!(
        at.tile_floor().x >= 31,
        "the mover must get past the occupied tile, not wait at {at:?}"
    );
}

/// #1937: while the blocker stays, every tick re-proposes the skipped waypoint.
/// A search the unit already holds (pending for several ticks) must survive
/// those repeats, or a multi-tick search never completes.
#[test]
fn a_pending_search_survives_repeated_skips_of_the_same_waypoint() {
    let (mut w, id, waypoint) = leg_ending_on_an_occupied_tile();
    let index = w.lookup[&id];
    w.advance_movement();
    // A search that has begun and is still pending after a slice of work.
    let mut planner = aoe_map::RoutePlanner::new(
        waypoint.tile_floor(),
        TileCoord::new(45, 30),
        crate::MAX_ROUTE_WORK_PER_ORDER,
    );
    let poll =
        w.poll_world_route_planner(&mut planner, 1, &|| false, UnitKind::Archer, PlayerId(0));
    assert!(matches!(poll, aoe_map::RoutePlannerPoll::Pending));
    w.store_planner(index, Some(planner));
    w.units[index].fast_route_tried = true;
    for tick in 0..6 {
        // No route work this tick: the search stays pending.
        w.planning_budget = Some(0);
        w.fast_route_budget = Some(0);
        w.advance_movement();
        assert!(
            w.units[index].planner.is_some() && w.units[index].fast_route_tried,
            "the held search is kept while the blocker stays (tick {tick}, order {:?})",
            w.units[index].order
        );
    }
    for _ in 0..40 {
        w.refill_route_budgets();
        w.advance_movement();
    }
    let at = w.unit(id).unwrap().position;
    assert!(at.tile_floor().x >= 31, "it must get past: {at:?}");
}

/// #1937: the route wait counts from the body's last step. A skip moves
/// nothing, so a repeat of the same failing plan must not restart the clock
/// that ends a hopeless order.
#[test]
fn skipping_the_same_waypoint_again_does_not_restart_the_route_wait() {
    let (mut w, id, _) = leg_ending_on_an_occupied_tile();
    let index = w.lookup[&id];
    w.units[index].planning_since = 1;
    w.advance_movement();
    assert!(w.unit(id).unwrap().planning, "the skip leaves it waiting");
    assert_eq!(
        w.units[index].planning_since,
        w.tick.0 - 1,
        "entering the wait through a skip stamps it"
    );
    w.units[index].planning_since = 1;
    w.units[index].state.planning = false;
    w.advance_movement();
    assert_eq!(
        w.units[index].planning_since, 1,
        "a repeat of the skip is no progress: the wait keeps its start"
    );
    for _ in 0..40 {
        w.refill_route_budgets();
        w.advance_movement();
    }
    let at = w.unit(id).unwrap().position;
    assert!(at.tile_floor().x >= 31, "it must get past: {at:?}");
    assert!(
        w.units[index].planning_since > 1,
        "a step ends the wait it came out of"
    );
}
