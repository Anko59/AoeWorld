use super::*;
use crate::game_world::movement_step::settling::{GIVE_UP_AFTER_TICKS, Obstruction};

#[test]
fn a_gatherer_resumes_the_same_job_after_traffic_gives_out() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Gold);
    world.set_unwatched_trips(false);
    let start = position(TileCoord::new(node.tile.x - 5, node.tile.y)).unwrap();
    let player = PlayerId(0);
    let camp = TileRect::from_xywh(node.tile.x + 2, node.tile.y - 1, 2, 2);
    world
        .insert_building(player, crate::BuildingKind::MiningCamp, camp, true)
        .unwrap();
    let gold = |world: &GameWorld| world.player_economy(player).unwrap().stockpile.gold;
    let before = gold(&world);
    let worker = world.spawn_villager(player, start).unwrap();
    world.issue_gather(player, worker, node.id).unwrap();
    let mut blockers = Vec::new();
    for (dx, dy) in [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ] {
        blockers.push(
            world
                .spawn_villager(
                    PlayerId(1),
                    WorldPosition::new(start.x + dx * 640, start.y + dy * 640),
                )
                .unwrap(),
        );
    }
    let index = world.lookup[&worker];
    // Start at the end of the obstruction wait to pin what movement reports
    // before gathering consumes the result in the same tick.
    world.units[index].obstruction = Some(Obstruction {
        goal: world.movement_order(worker).unwrap().destination,
        remaining: 5 * 1024,
        blocked: GIVE_UP_AFTER_TICKS,
        side: 1,
        last_tick: world.tick().0,
        search_tick: world.tick().0,
        pass_until: 0,
        stopper: None,
    });
    assert!(world.settle_obstructed_unit(index));
    assert_eq!(
        world.movement_failure(worker),
        Some(GameWorldError::PathBudgetExceeded)
    );
    world.advance_gathering(&mut |_| true, &mut Vec::new());
    assert_eq!(world.economy.gatherers[&worker].approach_failures, 0);
    for _ in 0..40 {
        world.advance();
        assert_eq!(world.gather_target(worker), Some(node.id));
    }
    for blocker in blockers {
        world.remove_unit(blocker);
    }
    for _ in 0..2000 {
        world.advance();
        if gold(&world) > before {
            assert_eq!(world.gather_target(worker), Some(node.id));
            return;
        }
    }
    panic!("the worker did not deliver after traffic cleared");
}

#[test]
fn an_expired_land_route_waits_before_restarting_its_job() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Gold);
    let start = position(TileCoord::new(node.tile.x - 5, node.tile.y)).unwrap();
    let player = PlayerId(0);
    let worker = world.spawn_villager(player, start).unwrap();
    world.issue_gather(player, worker, node.id).unwrap();
    let index = world.lookup[&worker];
    world.end_waiting_route(index, worker, true, &mut Vec::new());
    assert_eq!(world.units[index].unreachable_memo, None);
    world.advance_gathering(&mut |_| true, &mut Vec::new());
    assert_eq!(world.gather_target(worker), Some(node.id));
    assert!(world.movement_order(worker).is_none());
    assert_eq!(
        world.worker_activity(&world.unit(worker).unwrap()),
        UnitTask::Moving
    );

    for _ in 0..(2 * world.config.tick_hz) {
        world.advance();
        if world.movement_order(worker).is_some() {
            assert_eq!(world.gather_target(worker), Some(node.id));
            assert_eq!(world.economy.gatherers[&worker].approach_failures, 0);
            return;
        }
    }
    panic!("the route was never retried");
}

#[test]
fn a_crowded_worksite_can_repick_a_short_clear_approach() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Gold);
    let alternative =
        ResourceNode::starting(TileCoord::new(node.tile.x - 3, node.tile.y), node.kind).unwrap();
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    overlay
        .insert_starting_resource(generator, alternative)
        .unwrap();
    let wall = TileRect::from_xywh(node.tile.x, node.tile.y - 1, 1, 1);
    let player = PlayerId(0);
    world
        .insert_building(player, crate::BuildingKind::PalisadeWall, wall, true)
        .unwrap();
    let at = position(TileCoord::new(node.tile.x - 5, node.tile.y)).unwrap();
    let worker = world.spawn_villager(player, at).unwrap();
    world.issue_gather(player, worker, node.id).unwrap();
    assert_eq!(world.gather_target(worker), Some(node.id));
    world
        .economy
        .gatherers
        .update_progress(&worker, |task| task.crowded = true);
    assert!(world.repick_obstructed_gatherer(worker));
    assert_eq!(world.gather_target(worker), Some(alternative.id));
    assert!(!world.unit(worker).unwrap().planning);
}

#[test]
fn five_crowded_workers_can_repick_in_the_same_tick() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Gold);
    let wall = TileRect::from_xywh(node.tile.x, node.tile.y - 1, 1, 1);
    world
        .insert_building(PlayerId(0), crate::BuildingKind::PalisadeWall, wall, true)
        .unwrap();
    assert!(world.constrained_worksite(UnitKind::Villager, node.tile));
    world.advance();
    let before = world.gather_work().replacements;
    for dy in -2..=2 {
        let start = position(TileCoord::new(node.tile.x - 2, node.tile.y + dy)).unwrap();
        let worker = world.spawn_villager(PlayerId(0), start).unwrap();
        let mut task = GatherTask::new(node.id, node.tile, node.kind, None);
        task.crowded = true;
        world.economy.gatherers.insert(worker, task);
        assert!(!world.repick_obstructed_gatherer(worker));
    }
    assert_eq!(world.gather_work().replacements - before, 5);
}

/// Settling a blocked worker can book it a timed walk to a free side of its
/// tree or mine, in the middle of the step loop. The step on foot that followed
/// in the same tick once cut that walk to nothing, and the next order divided
/// by its length (seen in a late benchmark game).
#[test]
fn a_timed_walk_booked_while_others_step_is_not_walked_on_foot_too() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Gold);
    let player = PlayerId(0);
    world.set_human_seats(&[PlayerId(1)]);
    let start = position(TileCoord::new(node.tile.x - 3, node.tile.y)).unwrap();
    let worker = world.spawn_villager(player, start).unwrap();
    while !world.local_retry(worker) {
        world.advance();
    }
    world.set_unwatched_trips(false);
    world.issue_gather(player, worker, node.id).unwrap();
    world.set_unwatched_trips(true);
    assert!(!world.economy.commuting.contains_key(&worker));
    let taken = world.movement_order(worker).unwrap().destination;
    world.spawn_villager(player, taken).unwrap();
    let index = world.lookup[&worker];
    world.units[index].obstruction = Some(Obstruction {
        goal: taken,
        remaining: 3 * 1024,
        blocked: 16,
        side: 1,
        last_tick: world.tick().0,
        search_tick: world.tick().0,
        pass_until: 0,
        stopper: None,
    });

    world.advance();
    let (due, end) = world.economy.commuting[&worker];
    let order = world.movement_order(worker).unwrap();
    assert_ne!(end, taken);
    assert_eq!(world.unit(worker).unwrap().position, start);
    assert_eq!((order.origin, order.waypoint), (start, end));
    assert_eq!(order.travelled, 0);
    while world.tick().0 < due {
        world.advance();
    }
    assert_eq!(world.unit(worker).unwrap().position, end);
    assert_eq!(world.route_metrics.commute_arrivals, 1);
}
