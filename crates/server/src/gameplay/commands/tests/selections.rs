use super::*;
use aoe_core::{Formation, MAX_FORMATION_MEMBERS, PlayerId, TileCoord, WorldConfig};
use aoe_simulation::GameWorld;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn villagers() -> (GameWorld, Vec<EntityId>) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let ids = (0..MAX_FORMATION_MEMBERS as i32)
        .map(|i| {
            world
                .spawn_villager(PlayerId(0), at(16 + i % 64, 16 + i / 64))
                .unwrap()
        })
        .collect();
    (world, ids)
}

fn march(world: &mut GameWorld, ids: &[EntityId]) {
    let order = PendingAction::MoveSelection(SelectionMove {
        unit_ids: ids.to_vec(),
        formation: Formation::Line,
        destination: at(160, 160),
        queued: false,
        attack_move: false,
    });
    assert_eq!(apply(world, PlayerId(0), order), CommandResult::Accepted);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires PERFMON"]
fn scalar_selection_instructions() {
    let measure = |batch| {
        let (mut world, ids) = villagers();
        let mut counter = crate::gameplay::replay::counter::pinned().unwrap();
        if batch {
            march(&mut world, &ids);
        } else {
            for entity_id in ids {
                let action = PendingAction::Move {
                    entity_id,
                    destination: at(160, 160),
                    queued: false,
                    attack_move: false,
                };
                assert_eq!(
                    apply(&mut world, PlayerId(0), action),
                    CommandResult::Accepted
                );
            }
        }
        counter.disable().unwrap();
        let sample = counter.read_count_and_time().unwrap();
        assert_eq!(sample.time_enabled, sample.time_running);
        eprintln!("batch={batch} instructions={}", sample.count);
        sample.count
    };
    assert!(measure(true) < measure(false) / 2);
}

#[test]
fn a_mixed_stop_cancels_the_army_order_but_not_a_soldiers_own_order() {
    use aoe_simulation::UnitKind;
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let owner = PlayerId(0);
    let runner = w.spawn_kind(owner, UnitKind::Knight, at(21, 21)).unwrap();
    let other = w.spawn_kind(owner, UnitKind::Militia, at(22, 21)).unwrap();
    let g = w.spawn_kind(owner, UnitKind::Captain, at(22, 23)).unwrap();
    let target = at(75, 21);
    let order = PendingAction::Move {
        entity_id: runner,
        destination: target,
        queued: false,
        attack_move: false,
    };
    assert_eq!(apply(&mut w, owner, order), CommandResult::Accepted);
    march(&mut w, &[runner, other, g]);
    for _ in 0..30 {
        w.advance();
    }
    assert!(w.movement_order(other).is_some());
    let stop = PendingAction::StopSelection(vec![g, runner, other]);
    assert_eq!(apply(&mut w, owner, stop), CommandResult::Accepted);
    assert!(w.movement_order(other).is_none());
    assert_eq!(w.movement_order(runner).unwrap().destination, target);
    assert_eq!(w.captain_status(g).unwrap().army_size, 2);
    let mut reached = false;
    // A 54-tile outward ride at 1.35 tiles per second takes 40 seconds.
    // Check both the handover and the ride back after the mixed stop.
    let seconds = w.config().tick_hz;
    for _ in 0..60 * seconds {
        w.advance();
        reached |= w.unit(runner).unwrap().position == target;
    }
    assert!(reached, "his own order must finish before he returns");
    assert_eq!(w.captain_controller(runner), Some(g));
    assert!(w.unit(runner).unwrap().position.x < target.x);
    for _ in 0..30 * seconds {
        w.advance();
    }
    assert!(w.unit(runner).unwrap().position.tile_floor().x < 30);
    assert_eq!(w.captain_controller(runner), Some(g));
}

#[test]
fn each_commander_in_a_mixed_selection_gets_one_destination() {
    use aoe_simulation::UnitKind;
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let owner = PlayerId(0);
    let mut pair = |x| {
        let soldier = w.spawn_kind(owner, UnitKind::Militia, at(x, 21)).unwrap();
        let g = w.spawn_kind(owner, UnitKind::Captain, at(x, 23)).unwrap();
        (soldier, g)
    };
    let (a, first) = pair(21);
    let (b, second) = pair(65);
    let free = w.spawn_kind(owner, UnitKind::Archer, at(95, 21)).unwrap();
    march(&mut w, &[second, a, b, free, first]);
    for (soldier, commander) in [(a, first), (b, second)] {
        assert_eq!(w.captain_controller(soldier), Some(commander));
        assert_eq!(w.move_waypoints(commander), [(at(160, 160), true)]);
    }
    assert_eq!(w.captain_controller(free), None);
    assert!(w.movement_order(free).is_some());
}

#[test]
fn deleting_a_mixed_selection_dismisses_the_commander_and_releases_his_company() {
    let owner = PlayerId(0);
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let member = w.spawn_militia(owner, at(21, 21)).unwrap();
    let captain = w
        .spawn_kind(owner, aoe_simulation::UnitKind::Captain, at(22, 23))
        .unwrap();
    assert_eq!(w.captain_of(member), Some(captain));
    let order = PendingAction::Delete {
        entity_ids: vec![member, captain],
    };
    assert_eq!(apply(&mut w, owner, order), CommandResult::Accepted);
    assert!(w.unit(captain).is_none_or(|u| u.hp == 0));
    assert!(w.unit(member).is_some_and(|u| u.hp > 0));
    assert_eq!(w.captain_of(member), None);
}

#[test]
fn deleting_both_officers_releases_the_selected_soldier() {
    use aoe_simulation::UnitKind;
    let owner = PlayerId(0);
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let member = w.spawn_militia(owner, at(21, 21)).unwrap();
    let captain = w.spawn_kind(owner, UnitKind::Captain, at(22, 23)).unwrap();
    let general = w.spawn_kind(owner, UnitKind::General, at(24, 23)).unwrap();
    assert_eq!(w.captain_of(member), Some(captain));
    assert_eq!(w.general_of(captain), Some(general));
    let order = PendingAction::Delete {
        entity_ids: vec![general, member, captain],
    };
    assert_eq!(apply(&mut w, owner, order), CommandResult::Accepted);
    for id in [general, captain] {
        assert!(w.unit(id).is_none_or(|u| u.hp == 0));
    }
    assert!(w.unit(member).is_some_and(|u| u.hp > 0));
    assert_eq!(w.captain_of(member), None);
}

#[test]
fn a_mixed_posture_change_keeps_the_company_together() {
    use aoe_core::CombatStance;
    let owner = PlayerId(0);
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let member = w.spawn_militia(owner, at(21, 21)).unwrap();
    let captain = w
        .spawn_kind(owner, aoe_simulation::UnitKind::Captain, at(22, 23))
        .unwrap();
    let unit_ids = vec![member, captain];
    let shape = PendingAction::Formation {
        unit_ids: unit_ids.clone(),
        formation: Formation::Box,
        destination: None,
        queued: false,
        attack_move: false,
    };
    assert_eq!(apply(&mut w, owner, shape), CommandResult::Accepted);
    assert_eq!(w.formation(member), Some(Formation::Box));
    let stance = PendingAction::Stance {
        unit_ids,
        stance: CombatStance::StandGround,
    };
    assert_eq!(apply(&mut w, owner, stance), CommandResult::Accepted);
    assert_eq!(w.unit(member).unwrap().stance, CombatStance::StandGround);
    assert_eq!(w.captain_controller(member), Some(captain));
}
