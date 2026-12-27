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
fn the_starting_scout_passes_the_idle_villagers_and_town_center() {
    let (mut w, id) = GameWorld::default_with_village(Seed(1));
    let rect = w
        .buildings()
        .find(|b| b.kind == BuildingKind::TownCenter)
        .unwrap()
        .footprint;
    let goal = at(
        (rect.min.x + rect.max.x) / 2 + 20,
        (rect.min.y + rect.max.y) / 2,
    );
    w.issue_move(id, goal).unwrap();
    let destination = w.movement_order(id).unwrap().destination;
    for _ in 0..1000 {
        w.advance();
    }
    let i = w.lookup[&id];
    assert_eq!(
        w.unit(id).unwrap().position,
        destination,
        "order={:?}, route={:?}, obstruction={:?}",
        w.units[i].order,
        w.units[i].route.iter().take(4).collect::<Vec<_>>(),
        w.units[i].obstruction
    );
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

#[test]
fn spawn_overlap_repair_cannot_push_a_body_into_a_separated_neighbour() {
    let mut w = world();
    let origin = at(40, 40);
    let a = w.spawn_villager(PlayerId(0), origin).unwrap();
    w.spawn_villager(PlayerId(0), WorldPosition::new(origin.x + 100, origin.y))
        .unwrap();
    let c = w
        .spawn_villager(PlayerId(0), WorldPosition::new(origin.x - 420, origin.y))
        .unwrap();
    let index = w.lookup[&a];
    w.advance_spacing_indices(&mut Vec::new(), [index]);
    assert!(
        distance(w.unit(a).unwrap().position, w.unit(c).unwrap().position) >= 410 * 410,
        "repair may rearrange an existing overlap, never introduce a new one"
    );
    for _ in 0..200 {
        w.advance();
    }
    let ids = w.units().map(|u| u.id).collect::<Vec<_>>();
    for (n, &a) in ids.iter().enumerate() {
        for &b in &ids[n + 1..] {
            assert!(
                distance(w.unit(a).unwrap().position, w.unit(b).unwrap().position) >= 410 * 410
            );
        }
    }
}

/// #2277: no world count limits local detours. Forty movers, each with a body
/// in front of it, all ask in the same tick, and every one gets its detour:
/// the former budget gave four a tick and left the rest standing.
#[test]
fn every_mover_blocked_in_one_tick_gets_its_local_detour() {
    let mut w = world();
    let mut movers = Vec::new();
    for n in 0..40 {
        let (x, y) = (12 + n % 8 * 6, 12 + n / 8 * 6);
        let id = w.spawn_villager(PlayerId(0), at(x, y)).unwrap();
        w.spawn_villager(PlayerId(0), at(x + 1, y)).unwrap();
        w.issue_move_waypoints(id, &[at(x + 4, y)]).unwrap();
        movers.push(id);
    }
    let mut detoured = 0;
    for id in movers {
        let i = w.lookup[&id];
        let mut order = w.units[i].order.unwrap();
        detoured += usize::from(w.refine_unit_route(i, &mut order, &mut false, None));
    }
    assert_eq!(detoured, 40, "every blocked mover gets a detour this tick");
}
