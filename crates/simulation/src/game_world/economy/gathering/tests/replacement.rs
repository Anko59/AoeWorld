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
fn a_human_woodcutter_does_not_leave_a_spent_wood_for_distant_trees() {
    let (mut world, worker, mut task) = spent_worksite(ResourceKind::Wood);
    world.set_human_seats(&[PlayerId(0)]);
    assert!(!world.resume_resource(worker, &mut task));
    assert_eq!(world.gather_work().farther_trees, 0);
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

#[test]
fn an_unseen_cutter_skips_a_sealed_spot_on_a_reachable_tree() {
    let (mut w, tree) = cleared_work_area(ResourceKind::Wood);
    let player = PlayerId(0);
    let (x, y) = (tree.tile.x, tree.tile.y);
    // The first place on the work ring is free, but nobody can enter or
    // leave its tile. The same tree can be worked from the south.
    for (dx, dy) in [(-2, -1), (-1, -2), (0, -1), (-1, 0)] {
        w.insert_building(
            player,
            crate::BuildingKind::PalisadeWall,
            TileRect::from_xywh(x + dx, y + dy, 1, 1),
            true,
        )
        .unwrap();
    }
    let camp = TileRect::from_xywh(x - 6, y, 2, 2);
    w.insert_building(player, crate::BuildingKind::LumberCamp, camp, true)
        .unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_unwatched_trips(true);
    let from = position(TileCoord::new(x - 8, y)).unwrap();
    let id = w.spawn_villager(player, from).unwrap();
    let sealed = TileCoord::new(x - 1, y - 1);
    let spots = w.static_work_positions(UnitKind::Villager, tree.tile);
    assert_eq!(spots.inner[0].tile_floor(), sealed);
    let mut task = GatherTask::new(tree.id, tree.tile, tree.kind, None);
    assert!(w.office_approach(id, &mut task));
    assert_ne!(task.office_contact(), sealed, "parked in a sealed pocket");
    w.economy.gatherers.insert(id, task);
    w.advance();
    assert!(w.economy.gatherers[&id].remote.is_some());
}
