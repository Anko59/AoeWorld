use super::*;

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
    (w, id, waypoint)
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
