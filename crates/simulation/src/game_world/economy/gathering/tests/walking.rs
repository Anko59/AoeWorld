//! Moving gatherers wake on contact, failed orders, and job replacement.
use super::*;

fn returning(sleep: bool, start: TileCoord) -> (GameWorld, EntityId) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    w.set_work_sleep(sleep);
    let center = w
        .place_town_center(PlayerId(0), TileCoord::new(128, 128))
        .unwrap();
    let worker = w
        .spawn_villager(PlayerId(0), position(start).unwrap())
        .unwrap();
    let mut task = fresh_task();
    task.phase = GatherPhase::Returning;
    task.dropoff = Some(center);
    task.return_target = Some(TileCoord::new(127, 127));
    w.issue_task_move(worker, position(task.return_target.unwrap()).unwrap())
        .unwrap();
    let index = w.lookup[&worker];
    w.units[index].state.carried = Some(CarriedResource {
        kind: ResourceKind::Wood,
        amount: 10,
    });
    w.units[index].state.task = UnitTask::Returning;
    w.economy.gatherers.insert(worker, task);
    w.index_destination(worker);
    (w, worker)
}

#[test]
fn movement_termination_wakes_a_walker_without_a_changed_position() {
    let (mut on, worker) = returning(true, TileCoord::new(20, 20));
    let (mut off, _) = returning(false, TileCoord::new(20, 20));
    for tick in 0..240 {
        for w in [&mut on, &mut off] {
            if tick == 80 {
                let index = w.lookup[&worker];
                w.stop_movement(index);
                w.set_movement_error(index, Some(GameWorldError::Unreachable));
            }
            w.advance();
        }
        assert_eq!(
            on.canonical_hash_hex(),
            off.canonical_hash_hex(),
            "terminated walker at {tick}"
        );
    }
    assert!(
        on.movement_order(worker).is_some(),
        "a carrier retries another exit"
    );
}

#[test]
fn empty_gathering_drains_deferred_changes_before_a_new_job() {
    let (mut on, worker) = returning(true, TileCoord::new(116, 116));
    let (mut off, _) = returning(false, TileCoord::new(116, 116));
    let before = on.player_economy(PlayerId(0)).unwrap().stockpile.wood;
    for world in [&mut on, &mut off] {
        let task = world.economy.gatherers.remove(&worker).unwrap();
        world.economy.late_changed.push(worker);
        let mut changed = vec![worker];
        world.advance_gathering(&mut |_| true, &mut changed);
        assert!(world.economy.late_changed.is_empty());
        assert_eq!(changed, [worker]);
        world.economy.gatherers.insert(worker, task);
    }
    for tick in 0..700 {
        assert_eq!(on.advance(), off.advance(), "new job changes at {tick}");
        assert_eq!(
            on.canonical_hash_hex(),
            off.canonical_hash_hex(),
            "new job hash at {tick}"
        );
    }
    assert_eq!(
        on.player_economy(PlayerId(0)).unwrap().stockpile.wood,
        before + 10
    );
}
