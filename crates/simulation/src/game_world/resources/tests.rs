use super::*;
use aoe_map::{MapPackage, MapRequest, ObjectKind};

#[test]
fn a_paid_march_ignores_distant_closures_but_loses_a_blocked_tail() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, TileCoord, TileRect, WorldPosition};
    use aoe_map::RoutePlannerPoll;

    let mut w = crate::game_world::terrain_fixtures::build("gap").world;
    w.set_human_seats(&[PlayerId(1)]);
    let origin = TileCoord::new(20, 60);
    let kind = UnitKind::Militia;
    let id = w
        .spawn_kind(
            PlayerId(0),
            kind,
            WorldPosition::from_tile_center(origin).unwrap(),
        )
        .unwrap();
    let mut planner =
        crate::game_world::route_scheduler::leg_planner(origin, TileCoord::new(220, 60));
    let plan = w.poll_world_route_planner(&mut planner, 8192, &|| false, kind, PlayerId(0));
    let RoutePlannerPoll::Path(first) = plan else {
        panic!("expected a march")
    };
    let last = first.tiles.last().unwrap();
    let near = TileRect::from_xywh(last.x + 2, last.y, 1, 1);
    let far = TileRect::from_xywh(210, 60, 1, 1);
    assert!(planner.touches(near));
    assert!(!planner.planned_steps_area().unwrap().contains(far.min));
    let index = w.lookup[&id];
    w.store_planner(index, Some(planner));
    w.collision_opened(near);
    w.collision_closed(far);
    assert!(w.units[index].planner.is_some());
    w.collision_closed(near);
    assert!(w.units[index].planner.is_none());
}

#[test]
fn regrowing_neighbor_preserves_a_cut_trees_original_recovery_deadline() {
    let package = MapPackage::new(1, MapRequest::default(), Vec::new()).unwrap();
    let generator = package.generator();
    let [_, a, b, _] = (0..16)
        .flat_map(|y| (0..16).map(move |x| (x, y)))
        .flat_map(|(x, y)| generator.chunk(x, y).unwrap().resources)
        .find_map(|left| {
            let tree_at = |dx| {
                generator
                    .object_at(aoe_core::TileCoord::new(left.tile.x + dx, left.tile.y))
                    .filter(|node| node.object == ObjectKind::Tree)
            };
            (left.object == ObjectKind::Tree)
                .then(|| Some([left, tree_at(1)?, tree_at(2)?, tree_at(3)?]))
                .flatten()
        })
        .expect("four cardinally connected trees");
    let mut world = GameWorld::from_map(package.clone()).unwrap();
    let hz = u64::from(world.config.tick_hz);
    let cut = |world: &mut GameWorld, tree: ResourceNode| {
        world
            .prepare_resource_depletion(tree.id, tree.initial_amount)
            .unwrap()
            .commit();
    };
    cut(&mut world, a);
    world.tick = aoe_core::Tick(100 * hz);
    cut(&mut world, b);

    // Both cuts share a quiet deadline. Restore a snapshot where the second
    // site has a later pending retry, independent of its neighbor's growth.
    let mut snapshot = world.resource_snapshot([0; 32]).unwrap();
    assert_eq!(snapshot.recovery, vec![(900 * hz, a.id), (900 * hz, b.id)]);
    snapshot.recovery[1].0 += 100 * hz;
    let mut restored = GameWorld::from_map(package).unwrap();
    restored.tick = world.tick;
    restored
        .restore_resources(&snapshot, [0; 32], &|| false)
        .unwrap();
    for (tick, a_wood, b_wood) in [
        (1000 * hz, 10, 0),
        (1100 * hz - 1, 10, 0),
        (1100 * hz, 10, 10),
    ] {
        restored.tick = aoe_core::Tick(tick);
        restored.advance_resource_recovery(&mut |_| true);
        assert_eq!(restored.resource_remaining(a.id), Some(a_wood));
        assert_eq!(restored.resource_remaining(b.id), Some(b_wood));
    }
}

/// A wood felled together falls due together: it grows back clump by clump
/// within ten seconds, and every tree that has a neighbour grows.
#[test]
fn a_wood_felled_together_grows_back_within_ten_seconds() {
    let package = MapPackage::new(1, MapRequest::default(), Vec::new()).unwrap();
    let generator = package.generator();
    let cut: Vec<_> = (0..16)
        .flat_map(|y| (0..16).map(move |x| (x, y)))
        .flat_map(|(x, y)| generator.chunk(x, y).unwrap().resources)
        .filter(|node| {
            let tree_at = |dx| {
                generator
                    .object_at(aoe_core::TileCoord::new(node.tile.x + dx, node.tile.y))
                    .is_some_and(|node| node.object == ObjectKind::Tree)
            };
            // Every second tree of a row: its neighbour stays and seeds it.
            node.object == ObjectKind::Tree && (node.tile.x + node.tile.y) % 2 == 0 && tree_at(1)
        })
        .take(200)
        .collect();
    assert_eq!(cut.len(), 200, "the map has woods");
    let mut world = GameWorld::from_map(package).unwrap();
    for tree in &cut {
        world
            .prepare_resource_depletion(tree.id, tree.initial_amount)
            .unwrap()
            .commit();
    }
    let hz = u64::from(world.config.tick_hz);
    let grown = |world: &GameWorld| {
        cut.iter()
            .filter(|tree| world.resource_remaining(tree.id) > Some(0))
            .count()
    };
    let mut before = 0;
    for tick in 900 * hz..910 * hz {
        world.tick = aoe_core::Tick(tick);
        world.advance_resource_recovery(&mut |_| true);
        let now = grown(&world);
        assert!(now - before <= 32, "{} grew on one tick", now - before);
        before = now;
    }
    assert_eq!(before, cut.len());
}
