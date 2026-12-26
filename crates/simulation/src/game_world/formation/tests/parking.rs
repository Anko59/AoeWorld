use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn group() -> (GameWorld, [EntityId; 4], EntityId) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let ids = [70, 71, 72, 73].map(|x| w.spawn_militia(PlayerId(0), at(x, 70)).unwrap());
    w.set_human_seats(&[PlayerId(1)]);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, at(130, 70), false, true)
        .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    (w, ids, leader)
}

fn group_turn(w: &mut GameWorld) {
    let mut changed = Vec::new();
    w.rejoin_detached_members();
    w.advance_formations(&mut changed, &mut Default::default());
    w.engage_formations(&mut changed);
    w.tick.0 += 1;
}

fn awaiting_route() -> (GameWorld, [EntityId; 4], EntityId) {
    let (mut w, ids, leader) = group();
    let index = w.lookup[&leader];
    let mut order = w.units[index].order.unwrap();
    order.waypoint = order.origin;
    order.segment_length = 0;
    order.travelled = 0;
    w.units[index].order = Some(order);
    w.units[index].route.clear();
    w.units[index].state.planning = true;
    group_turn(&mut w);
    (w, ids, leader)
}

#[test]
fn a_parked_formation_does_no_group_work_and_keeps_its_search() {
    let (mut w, ids, leader) = awaiting_route();
    let destination = w.formations[&leader].destination;
    let before = w.route_scheduler_stats();
    assert_eq!(before.waiting_units, 1);
    let positions = ids.map(|id| w.unit(id).unwrap().position);
    let refusals = w.group_ride_refusals().collect::<Vec<_>>();
    for _ in 0..40 {
        assert_eq!(w.formation_step_bound(), 2);
        group_turn(&mut w);
    }
    let after = w.route_scheduler_stats();
    assert_eq!(after.waiting_units, 1);
    assert_eq!(w.active_mover_count(), 1);
    assert_eq!(w.movement_goal(leader), Some(destination));
    assert!(
        !w.active_movers.contains(leader),
        "the route waiter is out of the mover rotation"
    );
    assert_eq!(
        after.metrics.group_member_work,
        before.metrics.group_member_work
    );
    assert_eq!(w.group_ride_refusals().collect::<Vec<_>>(), refusals);
    assert_eq!(ids.map(|id| w.unit(id).unwrap().position), positions);
}

#[test]
fn a_parked_formation_wakes_on_an_enemy_arrival_but_not_its_own_seat() {
    let (mut w, _, leader) = awaiting_route();
    w.spawn_militia(PlayerId(0), at(75, 70)).unwrap();
    assert!(!w.active_movers.contains(leader));
    let enemy = w.spawn_militia(PlayerId(2), at(96, 70)).unwrap();
    assert!(
        w.active_movers.contains(leader),
        "enemy entered the watched chunk"
    );
    let before = w.route_scheduler_stats().metrics.group_member_work;
    group_turn(&mut w);
    assert!(w.route_scheduler_stats().metrics.group_member_work > before);
    assert_eq!(w.unit(enemy).unwrap().player, PlayerId(2));
}

#[test]
fn an_enemy_crossing_during_movement_wakes_the_waiting_carrier() {
    let (mut w, _, leader) = awaiting_route();
    let enemy = w.spawn_militia(PlayerId(2), at(128, 70)).unwrap();
    assert!(!w.active_movers.contains(leader));
    w.issue_move(enemy, at(125, 70)).unwrap();
    let crossed = (0..24).any(|_| {
        w.fast_route_budget = Some(0);
        w.planning_budget = Some(0);
        w.advance_movement();
        w.unit(enemy).unwrap().position.tile_floor().x < 128
    });
    assert!(crossed, "enemy stepped into the subscribed chunk");
    assert!(w.waiting_for_route(w.lookup[&leader]));
    assert!(w.active_movers.contains(leader));
}

#[test]
fn a_parked_formation_wakes_on_a_unit_zoom_view() {
    let (mut w, _, leader) = awaiting_route();
    let mut view = crate::HumanView {
        player: PlayerId(1),
        region: TileRect::from_xywh(65, 65, 15, 15),
        unit_zoom: false,
    };
    w.set_human_views(&[view]);
    assert!(!w.active_movers.contains(leader));
    view.unit_zoom = true;
    w.set_human_views(&[view]);
    assert!(w.active_movers.contains(leader));
    let before = w.route_scheduler_stats().metrics.group_member_work;
    group_turn(&mut w);
    assert!(w.route_scheduler_stats().metrics.group_member_work > before);
}

/// The margin of either camera leaves the map of 256 tiles on one side (#2895).
#[test]
fn a_parked_formation_wakes_under_a_camera_at_the_edge_of_the_map() {
    for region in [
        TileRect::from_xywh(10, 60, 50, 20),
        TileRect::from_xywh(80, 60, 170, 20),
    ] {
        let (mut w, _, leader) = awaiting_route();
        w.set_human_views(&[crate::HumanView {
            player: PlayerId(1),
            region,
            unit_zoom: true,
        }]);
        assert!(w.active_movers.contains(leader), "{region:?}");
    }
}

#[test]
fn a_fixed_fogged_camera_wakes_a_parked_group_on_the_viewers_own_sight() {
    let (mut w, _, leader) = awaiting_route();
    let viewer = PlayerId(1);
    w.spawn_militia(viewer, at(220, 220)).expect("far scout");
    let view = crate::HumanView {
        player: viewer,
        region: TileRect::from_xywh(65, 65, 15, 15),
        unit_zoom: true,
    };
    let tile = TileCoord::new(70, 70);
    w.set_human_views(&[view]);
    assert_eq!(w.human_views(), &[view]);
    assert!(!w.unit_visible_to(viewer, leader));
    assert!(!w.watched_tile(tile));
    assert!(!w.active_movers.contains(leader));

    let watcher = w.allocate_entity_id().expect("watcher");
    w.update_observer(watcher, Some((viewer, tile, 4)));
    w.set_human_views(&[view]);
    assert!(w.unit_visible_to(viewer, leader));
    assert!(w.watched_tile(tile));
    assert!(w.active_movers.contains(leader));
    assert_eq!(w.counters()["hidden_cameras"], 1);

    w.update_observer(watcher, None);
    w.set_human_views(&[view]);
    assert!(!w.unit_visible_to(viewer, leader));
    assert!(w.watched_tile(tile));
    w.tick.0 += w.config.ticks(40);
    w.set_human_views(&[view]);
    assert!(!w.watched_tile(tile));
    assert_eq!(w.human_views(), &[view]);
    assert_eq!(w.counters()["hidden_cameras"], 3);
}

/// The same camera with the fog switched off by its person (#2529): what it
/// shows is really looked at, wherever the player's units stand.
#[test]
fn a_camera_that_sees_everything_wakes_a_parked_group_no_unit_of_the_viewer_sees() {
    let (mut w, _, leader) = awaiting_route();
    let viewer = PlayerId(1);
    w.spawn_militia(viewer, at(220, 220)).expect("far scout");
    let fogged = crate::HumanView {
        player: viewer,
        region: TileRect::from_xywh(65, 65, 15, 15),
        unit_zoom: true,
    };
    let tile = TileCoord::new(70, 70);
    w.set_human_views(&[fogged]);
    assert!(!w.watched_tile(tile));
    assert!(!w.active_movers.contains(leader));
    let everything = crate::HumanView {
        player: crate::HumanView::SEES_ALL,
        ..fogged
    };
    w.set_human_views(&[everything]);
    assert!(w.watched_tile(tile));
    assert!(w.active_movers.contains(leader));
    w.set_human_views(&[fogged]);
    w.tick.0 += w.config.ticks(40);
    w.set_human_views(&[fogged]);
    assert!(!w.watched_tile(tile), "the fog is back");
}

#[test]
fn a_parked_formation_wakes_on_a_queued_order() {
    let (mut w, ids, leader) = awaiting_route();
    let next = at(140, 80);
    assert!(!w.active_movers.contains(leader));
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, next, true, false)
        .unwrap();
    assert!(w.active_movers.contains(leader));
    assert_eq!(
        w.formation_waypoints(ids[0])
            .unwrap()
            .last()
            .unwrap()
            .position,
        next
    );
}

/// A group nobody watches whose route ended arrives by placement (B3, #978):
/// every member stands on its final slot, so the returning camera finds it
/// formed and nothing moves.
#[test]
fn an_unwatched_formation_that_finished_its_route_arrives_formed() {
    let (mut w, ids, leader) = group();
    let index = w.lookup[&leader];
    w.units[index].order = None;
    w.units[index].state.planning = false;
    w.active_movers.remove(leader);
    let g = w.formations.get_mut(&leader).unwrap();
    g.anchor = g.destination;
    g.progress = g.path.end();
    let goals = ids.map(|id| {
        let g = &w.formations[&leader];
        g.members[g.member_index(id).unwrap()].goal
    });
    group_turn(&mut w);
    for (id, goal) in ids.into_iter().zip(goals) {
        let unit = w.unit(id).unwrap();
        assert!(!unit.moving);
        assert_eq!(unit.task, UnitTask::Idle);
        assert_eq!(unit.position, goal, "{id:?} stands on its final slot");
    }
    let positions = ids.map(|id| w.unit(id).unwrap().position);
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(1),
        region: TileRect::from_xywh(65, 65, 15, 15),
        unit_zoom: true,
    }]);
    for _ in 0..8 {
        group_turn(&mut w);
    }
    assert_eq!(ids.map(|id| w.unit(id).unwrap().position), positions);
}

/// A finished group is never placed among enemies at its destination: its
/// verdict looked round its members, sixty tiles back, and saw none.
#[test]
fn an_unwatched_formation_does_not_arrive_by_placement_among_enemies() {
    let (mut w, ids, leader) = group();
    let index = w.lookup[&leader];
    w.units[index].order = None;
    w.units[index].state.planning = false;
    w.active_movers.remove(leader);
    let g = w.formations.get_mut(&leader).unwrap();
    g.anchor = g.destination;
    g.progress = g.path.end();
    w.spawn_kind(PlayerId(2), UnitKind::Militia, at(132, 72))
        .unwrap();
    let enemy = |w: &GameWorld| {
        w.group_ride_refusals()
            .find(|(name, _)| *name == "enemy")
            .map_or(0, |(_, n)| n)
    };
    let before = enemy(&w);
    group_turn(&mut w);
    assert!(enemy(&w) > before, "the landing's enemy was seen");
    for id in ids {
        let x = w.unit(id).unwrap().position.x;
        assert!(x < 80 * 1024, "{id:?} was set by the enemy at x {x}");
    }
}

#[test]
fn a_parked_carrier_rejoins_the_mover_rotation_when_its_search_answers() {
    let (mut w, _, leader) = awaiting_route();
    let index = w.lookup[&leader];
    assert!(!w.active_movers.contains(leader));
    for _ in 0..8 {
        w.serve_route_searches(u32::MAX, &mut Vec::new());
        if !w.units[index].route.is_empty() {
            break;
        }
    }
    assert!(
        !w.units[index].route.is_empty(),
        "the parked carrier still got a route"
    );
    assert!(w.active_movers.contains(leader));
}

#[test]
fn parking_and_waking_play_the_same_at_one_and_four_workers() {
    let play = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, ids, leader) = awaiting_route();
                for _ in 0..20 {
                    group_turn(&mut w);
                }
                assert!(!w.active_movers.contains(leader));
                let mut hashes = vec![w.canonical_hash()];
                w.issue_formation_move(
                    PlayerId(0),
                    &ids,
                    Formation::Line,
                    at(115, 90),
                    false,
                    false,
                )
                .unwrap();
                for _ in 0..120 {
                    w.advance_movement();
                    hashes.push(w.canonical_hash());
                }
                hashes
            })
    };
    assert_eq!(play(1), play(4));
}

#[test]
fn a_parked_formation_wakes_when_a_hostile_building_is_indexed() {
    let (mut w, _, leader) = awaiting_route();
    assert!(!w.active_movers.contains(leader));
    w.insert_building(
        PlayerId(2),
        crate::BuildingKind::PalisadeWall,
        TileRect::from_xywh(96, 70, 1, 1),
        true,
    )
    .unwrap();
    assert!(w.active_movers.contains(leader));
}

#[test]
fn a_parked_group_hands_off_its_waiting_route_when_its_carrier_leaves() {
    let (mut w, ids, leader) = awaiting_route();
    assert!(!w.active_movers.contains(leader));
    w.leave_group(leader);
    let replacement = ids.into_iter().find(|&id| id != leader).unwrap();
    assert_eq!(w.formation(replacement), Some(Formation::Line));
    assert!(w.active_movers.contains(replacement));
    assert_eq!(w.route_scheduler_stats().waiting_units, 1);
    w.spawn_militia(PlayerId(2), at(75, 70)).unwrap();
    assert!(!w.active_movers.contains(leader));
}

#[test]
fn a_parked_carrier_stays_parked_when_an_unfinished_search_renews() {
    let (mut w, _, leader) = awaiting_route();
    let index = w.lookup[&leader];
    w.formations.get_mut(&leader).unwrap().progress = 1024;
    w.group_route_failed(
        index,
        Some(GameWorldError::PathBudgetExceeded),
        0,
        None,
        &mut Vec::new(),
    );
    assert_eq!(w.route_scheduler_stats().waiting_units, 1);
    assert!(!w.active_movers.contains(leader));
}
