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

#[test]
fn a_walkers_last_blocker_leaving_between_ticks_releases_the_work_spot() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Gold);
    let at = position(node.tile).unwrap();
    let beside = WorldPosition::new(
        node.tile.x * aoe_core::FIXED_SUBUNITS_PER_TILE
            - UnitKind::Villager.collision_radius()
            - 64,
        at.y,
    );
    let worker = world.spawn_villager(PlayerId(0), beside).unwrap();
    let away = position(TileCoord::new(node.tile.x - 6, node.tile.y)).unwrap();
    world.issue_move(worker, away).unwrap();
    let blocker = world.spawn_villager(PlayerId(1), beside).unwrap();
    let task = GatherTask::new(node.id, node.tile, node.kind, None);
    let index = world.lookup[&worker];
    assert!(world.gather_contact_geometry(index, &task));
    assert!(world.gatherer_walks(index, &task));
    world.economy.gatherers.insert(worker, task);
    world.sleep_walking_gatherer(worker);
    assert!(world.economy.gatherers.walking(worker));

    // Only the old tile touches the worker. Multiple changes to the
    // blocker must still wake the worker before this gathering pass.
    world
        .collisions
        .relocate(blocker, beside.tile_floor(), away, false);
    let moved = &mut world.units[world.lookup[&blocker]].state;
    moved.previous_position = beside;
    moved.position = away;
    world.economy.late_changed = vec![blocker, blocker];
    world.wake_before_gathering(&[]);
    assert_eq!(world.economy.gatherers.next_awake(None), Some(worker));
}
