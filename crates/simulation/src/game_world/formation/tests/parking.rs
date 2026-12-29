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
