use super::*;

pub(super) fn cleared_work_area(kind: ResourceKind) -> (GameWorld, ResourceNode) {
    let (mut world, original) = resource_mainland();
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    overlay
        .deplete(generator, original.id, original.initial_amount)
        .unwrap();
    let tile = (40..210)
        .flat_map(|y| (40..210).map(move |x| TileCoord::new(x, y)))
        .find(|at| {
            (-10..=4).all(|dx| {
                (-3..=3).all(|dy| {
                    let tile = TileCoord::new(at.x + dx, at.y + dy);
                    generator.object_at(tile).is_none()
                        && generator.tile_at(tile).is_some_and(|t| t.passable)
                })
            })
        })
        .expect("clear deterministic work area");
    let node = ResourceNode::starting(tile, kind).unwrap();
    overlay.insert_starting_resource(generator, node).unwrap();
    (world, node)
}

#[test]
fn failed_gold_trip_retargets_from_the_worker_side_of_a_closed_ring() {
    let (mut world, old) = cleared_work_area(ResourceKind::Gold);
    let alternative =
        ResourceNode::starting(TileCoord::new(old.tile.x - 7, old.tile.y), old.kind).unwrap();
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    overlay
        .insert_starting_resource(generator, alternative)
        .unwrap();
    let worker = world
        .spawn_villager(
            PlayerId(0),
            position(TileCoord::new(old.tile.x - 5, old.tile.y)).unwrap(),
        )
        .unwrap();
    world.issue_gather(PlayerId(0), worker, old.id).unwrap();
    for dy in -2..=2_i32 {
        for dx in -2..=2_i32 {
            if dx.abs() == 2 || dy.abs() == 2 {
                world
                    .insert_building(
                        PlayerId(0),
                        crate::BuildingKind::PalisadeWall,
                        TileRect::from_xywh(old.tile.x + dx, old.tile.y + dy, 1, 1),
                        true,
                    )
                    .unwrap();
            }
        }
    }
    let index = world.lookup[&worker];
    world.stop_movement(index);
    world.set_movement_error(index, Some(GameWorldError::Unreachable));
    world.advance_gathering(&mut |_| true, &mut Vec::new());
    assert_eq!(
        world.gather_target(worker),
        Some(alternative.id),
        "the next job must be reachable from the worker, even if it is outside the old work area"
    );
}

#[test]
fn exhausted_workers_choose_from_the_used_dropoff_for_wood_gold_and_stone() {
    for kind in [ResourceKind::Wood, ResourceKind::Gold, ResourceKind::Stone] {
        let (mut world, old) = cleared_work_area(kind);
        let camp_tile = TileCoord::new(old.tile.x - 9, old.tile.y - 2);
        let camp = world.place_town_center(PlayerId(0), camp_tile).unwrap();
        let near_camp = TileCoord::new(old.tile.x - 3, old.tile.y);
        let near_old = TileCoord::new(old.tile.x + 1, old.tile.y);
        let Terrain::Map { generator, overlay } = &mut world.terrain else {
            unreachable!()
        };
        let mut ids = Vec::new();
        for tile in [near_camp, near_old] {
            let node = ResourceNode::starting(tile, kind).unwrap();
            overlay.insert_starting_resource(generator, node).unwrap();
            ids.push(node.id);
        }
        overlay
            .deplete(generator, old.id, old.initial_amount)
            .unwrap();
        let worker = world
            .spawn_villager(
                PlayerId(0),
                position(TileCoord::new(old.tile.x - 5, old.tile.y)).unwrap(),
            )
            .unwrap();
        let mut task = fresh_task();
        task.node = old.id;
        task.tile = old.tile;
        task.kind = kind;
        task.dropoff = Some(camp);
        assert!(world.resume_resource(worker, &mut task));
        assert_eq!(
            task.node, ids[0],
            "{kind:?}: rank from the drop-off, not the exhausted node"
        );
    }
}

#[test]
fn an_unseen_cutter_reserves_the_next_tree_without_a_separate_commute() {
    let (mut w, old) = cleared_work_area(ResourceKind::Wood);
    let at = |dx| TileCoord::new(old.tile.x + dx, old.tile.y);
    let next = ResourceNode::starting(at(1), old.kind).unwrap();
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    overlay.insert_starting_resource(generator, next).unwrap();
    overlay
        .deplete(generator, old.id, old.initial_amount)
        .unwrap();
    let camp = TileRect::from_xywh(old.tile.x - 4, old.tile.y, 2, 2);
    w.insert_building(PlayerId(0), crate::BuildingKind::LumberCamp, camp, true)
        .unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_unwatched_trips(true);
    let from = position(at(-8)).unwrap();
    let id = w.spawn_villager(PlayerId(0), from).unwrap();
    let mut task = GatherTask::new(old.id, old.tile, old.kind, None);
    assert!(w.resume_resource(id, &mut task));
    assert_eq!(task.node, next.id);
    assert!(task.office_spot.is_some());
    assert_eq!(task.work_position, Some(from));
    assert!(w.movement_order(id).is_none());
    assert_eq!(w.route_metrics.commute_starts, 0);
    assert_eq!(w.route_metrics.searches_started, 0);
    w.economy.gatherers.insert(id, task);
    w.advance();
    assert!(w.economy.gatherers[&id].remote.is_some());
}

#[test]
fn a_long_dropoff_trip_still_replaces_a_tree_in_the_reachable_work_area() {
    let (mut world, old) = cleared_work_area(ResourceKind::Wood);
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    let camp_tile = (old.tile.y..old.tile.y + 20)
        .flat_map(|y| (old.tile.x + 40..old.tile.x + 60).map(move |x| TileCoord::new(x, y)))
        .find(|at| {
            (0..4).all(|dy| {
                (0..4).all(|dx| {
                    generator
                        .object_at(TileCoord::new(at.x + dx, at.y + dy))
                        .is_none()
                })
            })
        })
        .expect("clear distant Town Center");
    let next = ResourceNode::starting(
        TileCoord::new(old.tile.x + 1, old.tile.y),
        ResourceKind::Wood,
    )
    .unwrap();
    overlay.insert_starting_resource(generator, next).unwrap();
    overlay
        .deplete(generator, old.id, old.initial_amount)
        .unwrap();
    let camp = world.place_town_center(PlayerId(0), camp_tile).unwrap();
    let worker = world
        .spawn_villager(
            PlayerId(0),
            position(TileCoord::new(camp_tile.x - 1, camp_tile.y)).unwrap(),
        )
        .unwrap();
    let mut task = fresh_task();
    task.node = old.id;
    task.tile = old.tile;
    task.dropoff = Some(camp);
    let before = world.gather_work();
    assert!(
        world.resume_resource(worker, &mut task),
        "the search bound is local to the forest, not the long return trip"
    );
    assert_eq!(task.node, next.id);
    let after = world.gather_work();
    assert_eq!(
        after.replacement_candidates - before.replacement_candidates,
        1
    );
    assert_eq!(
        after.work_spots - before.work_spots,
        1,
        "the first move uses the free positions just ranked for this tree"
    );
}

#[test]
fn queued_land_work_waits_for_movers_without_targeting_a_settled_body() {
    let (mut w, node) = cleared_work_area(ResourceKind::Wood);
    let id = w
        .spawn_villager(
            PlayerId(0),
            position(TileCoord::new(node.tile.x - 2, node.tile.y)).unwrap(),
        )
        .unwrap();
    w.issue_gather(PlayerId(0), id, node.id).unwrap();
    let points = w.static_work_positions(UnitKind::Villager, node.tile);
    let occupants = points
        .inner
        .iter()
        .enumerate()
        .map(|(i, &at)| w.spawn_villager(PlayerId(u16::from(i != 0)), at).unwrap())
        .collect::<Vec<_>>();
    w.issue_gather(PlayerId(0), occupants[0], node.id).unwrap();
    w.advance();
    assert_eq!(
        w.unit(occupants[0]).unwrap().task,
        crate::UnitTask::Gathering
    );
    assert!(
        !w.queue_resource_approach(id, node.tile),
        "settled occupants cannot clear a queue"
    );
    let first = w.unit(occupants[0]).unwrap().position;
    w.issue_move(occupants[0], WorldPosition::new(first.x - 1024, first.y))
        .unwrap();
    assert!(w.unit(occupants[0]).unwrap().moving);
    assert!(
        w.queue_resource_approach(id, node.tile),
        "moving traffic can clear the work point"
    );
    for _ in 0..200 {
        w.advance();
        if w.unit(id).unwrap().carried.is_some() {
            return;
        }
    }
    panic!("queued work must finish its approach and collect");
}

/// The last tree of a spent wood, and one more of the kind 15 tiles away.
fn spent_worksite(kind: ResourceKind) -> (GameWorld, EntityId, GatherTask) {
    let (mut world, old) = cleared_work_area(kind);
    let from = TileCoord::new(old.tile.x - 2, old.tile.y);
    let worker = world
        .spawn_villager(PlayerId(0), position(from).unwrap())
        .unwrap();
    let away = |t: TileCoord| distance_squared(t, old.tile);
    let next = (-18..=18)
        .flat_map(|dy| (-18..=18).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| TileCoord::new(old.tile.x + dx, old.tile.y + dy))
        .filter(|&t| away(t) > 12 * 12 && away(t) <= 18 * 18)
        .find(|&t| world.tile_passable(t) && world.walking_resource_reachable(worker, t))
        .expect("open ground 15 tiles away");
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    let next = ResourceNode::starting(next, kind).unwrap();
    overlay.insert_starting_resource(generator, next).unwrap();
    while let Some(near) = world.nearest_resource(old.tile, kind, 10, None) {
        let Terrain::Map { generator, overlay } = &mut world.terrain else {
            unreachable!()
        };
        overlay
            .deplete(generator, near.id, near.initial_amount)
            .unwrap();
    }
    let mut task = fresh_task();
    task.node = old.id;
    task.tile = old.tile;
    task.kind = kind;
    (world, worker, task)
}

#[test]
fn a_woodcutter_goes_on_to_the_next_trees_of_a_spent_wood() {
    let (mut world, worker, mut task) = spent_worksite(ResourceKind::Wood);
    let old = task.tile;
    assert!(world.resume_resource(worker, &mut task));
    let far = distance_squared(task.tile, old);
    assert!((101..=400).contains(&far), "{far}");
    assert_eq!(world.gather_work().farther_trees, 1);
}

#[test]
fn a_human_woodcutter_does_not_leave_a_spent_wood_for_distant_trees() {
    let (mut world, worker, mut task) = spent_worksite(ResourceKind::Wood);
    world.set_human_seats(&[PlayerId(0)]);
    assert!(!world.resume_resource(worker, &mut task));
    assert_eq!(world.gather_work().farther_trees, 0);
}

#[test]
fn a_miner_does_not_walk_off_to_another_field() {
    let (mut world, worker, mut task) = spent_worksite(ResourceKind::Gold);
    assert!(!world.resume_resource(worker, &mut task));
}

/// A villager on its way to the one tree of the map, with `pieces` of work
/// kept from an emptied one, and a Lumber Camp beside it. Its owner gave the
/// order in view and, unless `watched`, looked away at once: it walks on.
fn cutter_with_kept_work(pieces: u64, watched: bool) -> (GameWorld, EntityId) {
    let (mut w, node) = resource_mainland();
    let player = PlayerId(0);
    let camp = TileRect::from_xywh(node.tile.x + 3, node.tile.y, 2, 2);
    w.insert_building(player, crate::BuildingKind::LumberCamp, camp, true)
        .unwrap();
    w.set_unwatched_trips(true);
    w.set_human_seats(&[player]);
    w.set_human_views(&[crate::HumanView {
        player,
        region: TileRect::from_xywh(node.tile.x - 16, node.tile.y - 16, 32, 32),
        unit_zoom: true,
    }]);
    let at = position(TileCoord::new(node.tile.x - 9, node.tile.y)).unwrap();
    let id = w.spawn_villager(player, at).unwrap();
    w.issue_gather(player, id, node.id).unwrap();
    w.advance();
    let task = w.economy.gatherers.get(&id).unwrap();
    assert_eq!(task.phase, GatherPhase::Approaching, "it has yet to walk");
    let kept = pieces * u64::from(w.config.tick_hz) * 1_000_000;
    let gatherers = &mut w.economy.gatherers;
    gatherers.update_progress(&id, |task| task.credits = kept);
    if !watched {
        w.set_human_views(&[]);
    }
    (w, id)
}

/// In view a cutter with ten pieces of kept work took one a tick.
#[test]
fn kept_work_is_no_burst_of_wood_when_somebody_looks() {
    let (mut w, id) = cutter_with_kept_work(8, true);
    let in_hand = |w: &GameWorld| w.unit(id).unwrap().carried.map_or(0, |load| load.amount);
    let ticks = 60 * w.config.tick_hz;
    let first = (0..ticks).find(|_| {
        w.advance();
        in_hand(&w) > 0
    });
    assert!(first.is_some(), "the villager never began");
    for _ in 0..5 * w.config.tick_hz {
        w.advance();
    }
    let cut = in_hand(&w);
    assert!(cut <= 4, "{cut} pieces in five seconds");
}

/// A person's own cutter walks to the next tree while the camera is elsewhere:
/// what it had cut before counts there.
#[test]
fn kept_work_brings_the_wood_of_a_cutter_nobody_sees_home_sooner() {
    let home_after = |pieces: u64| {
        let (mut w, id) = cutter_with_kept_work(pieces, false);
        let task = w.economy.gatherers.get(&id).unwrap();
        let rate = w.gather_tick_rate(w.lookup[&id], task);
        let piece = u64::from(w.config.tick_hz) * 1_000_000 / rate;
        let wood = |w: &GameWorld| w.player_economy(PlayerId(0)).unwrap().stockpile.wood;
        let before = wood(&w);
        let ticks = 180 * u64::from(w.config.tick_hz);
        let home = (1..=ticks).find(|_| {
            w.advance();
            wood(&w) > before
        });
        (home.expect("no wood came home"), piece)
    };
    let ((plain, piece), (kept, _)) = (home_after(0), home_after(8));
    assert!(
        kept + 7 * piece <= plain,
        "{kept} ticks with eight pieces kept, {plain} without, {piece} a piece"
    );
}
