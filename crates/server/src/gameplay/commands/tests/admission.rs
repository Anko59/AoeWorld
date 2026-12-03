use super::*;

#[tokio::test]
async fn shared_pages_cannot_expand_the_match_command_storage_budget() {
    let service = GameplayService::new(Seed(7));
    let mut receivers = Vec::new();
    for _ in 0..=MAX_PENDING_COMMANDS_GLOBAL / 256 {
        let (sender, receiver) = mpsc::channel(256);
        receivers.push(receiver);
        let (id, _) = service.register(None, sender).await;
        for sequence in 1..=256 {
            service.queue_stop(id, sequence, EntityId(0)).await;
        }
    }
    let sessions = service.sessions.lock().await;
    assert_eq!(total_pending(&sessions), MAX_PENDING_COMMANDS_GLOBAL);
    let rejected = receivers
        .iter_mut()
        .flat_map(|receiver| {
            let mut messages = Vec::new();
            while let Ok(message) = receiver.try_recv() {
                messages.push(message);
            }
            messages
        })
        .filter(|message| {
            matches!(
                message,
                GameplayServerMessage::CommandAck {
                    result: CommandResult::RejectedQueueFull,
                    ..
                }
            )
        })
        .count();
    assert_eq!(rejected, 256);
}

#[test]
fn general_only_move_is_owner_checked_and_leaves_the_army_in_place() {
    use aoe_core::PlayerId;
    let (mut world, _) = aoe_simulation::GameWorld::default_with_village(Seed(7));
    let at = |x: i32| WorldPosition::new(x * 1024 + 512, 100 * 1024 + 512);
    let soldier = world
        .spawn_kind(PlayerId(0), aoe_simulation::UnitKind::Militia, at(100))
        .unwrap();
    let general = world
        .spawn_kind(PlayerId(0), aoe_simulation::UnitKind::General, at(102))
        .unwrap();
    let action = |entity_id| PendingAction::GeneralMoveAlone {
        entity_id,
        destination: at(140),
    };
    assert_eq!(
        apply(&mut world, PlayerId(1), action(general)),
        CommandResult::RejectedNotOwner
    );
    assert!(matches!(
        apply(&mut world, PlayerId(0), action(soldier)),
        CommandResult::RejectedWrongUnitKind
    ));
    assert_eq!(
        apply(&mut world, PlayerId(0), action(general)),
        CommandResult::Accepted
    );
    let start = world.unit(soldier).unwrap().position;
    for _ in 0..300 {
        world.advance();
    }
    assert_eq!(world.unit(soldier).unwrap().position, start);
    assert!(world.unit(general).unwrap().position.x > 120 * 1024);
}

#[test]
fn general_train_and_mix_are_owner_checked_and_gate_recruiting() {
    use aoe_core::PlayerId;
    let (mut world, _) = aoe_simulation::GameWorld::default_with_village(Seed(7));
    let at = |x: i32| WorldPosition::new(x * 1024 + 512, 100 * 1024 + 512);
    let general = world
        .spawn_kind(PlayerId(0), aoe_simulation::UnitKind::General, at(102))
        .unwrap();
    let train = |enabled| PendingAction::GeneralTraining {
        entity_id: general,
        enabled,
    };
    let mix = |mix| PendingAction::GeneralMix {
        entity_id: general,
        mix,
    };
    assert_eq!(
        apply(&mut world, PlayerId(1), train(true)),
        CommandResult::RejectedNotOwner
    );
    assert_eq!(
        apply(&mut world, PlayerId(0), train(true)),
        CommandResult::Accepted
    );
    assert!(world.general_status(general).unwrap().training);
    assert_eq!(
        apply(&mut world, PlayerId(0), mix([0, 100, 0, 0, 0])),
        CommandResult::Accepted
    );
    assert_eq!(
        world.general_status(general).unwrap().mix,
        [0, 100, 0, 0, 0]
    );
    assert_ne!(
        apply(&mut world, PlayerId(0), mix([101, 0, 0, 0, 0])),
        CommandResult::Accepted
    );
}

#[test]
fn vassal_development_cannot_be_changed_by_another_owner() {
    use aoe_core::PlayerId;
    use aoe_simulation::{GameWorld, UnitKind};
    let (mut world, _) = GameWorld::vassal_defense_demo(Seed(7)).unwrap();
    world.advance();
    world.advance();
    let vassal = world
        .buildings()
        .flat_map(|b| b.garrison.to_vec())
        .find(|g| g.unit.kind == UnitKind::Vassal)
        .unwrap()
        .unit
        .id;
    let order = |settings| PendingAction::VassalSettings {
        vassal_id: vassal,
        settings,
    };
    let before = world.canonical_hash();
    assert_eq!(
        apply(&mut world, PlayerId(1), order([20, 50, 80])),
        CommandResult::RejectedNotOwner
    );
    assert_eq!(
        apply(&mut world, PlayerId(0), order([20, 110, 80])),
        CommandResult::RejectedInvalidTarget
    );
    assert_eq!(world.canonical_hash(), before);
    assert_eq!(
        apply(&mut world, PlayerId(0), order([20, 50, 80])),
        CommandResult::Accepted
    );
    assert_eq!(
        world.vassal_status(vassal).unwrap().settings.percentages(),
        [20, 50, 80]
    );
}

#[tokio::test]
async fn stop_and_auto_scout_apply_a_large_selection_in_one_tick() {
    let service = GameplayService::selection_orders_demo(Seed(7)).unwrap();
    let (sender, mut receiver) = mpsc::channel(32);
    let (session, _) = service.register(None, sender).await;
    let scouts = service
        .world
        .read()
        .await
        .units()
        .filter(|unit| unit.kind == aoe_simulation::UnitKind::LightCavalry)
        .map(|unit| unit.id)
        .collect::<Vec<_>>();
    assert_eq!(scouts.len(), 30);
    let count_scouting = || async {
        let world = service.world.read().await;
        scouts
            .iter()
            .filter(|&&id| world.unit(id).unwrap().auto_scout)
            .count()
    };

    service
        .queue_auto_scout_selection(session, 1, scouts.clone(), true)
        .await;
    service.tick().await;
    assert_eq!(count_scouting().await, scouts.len());

    service
        .queue_stop_selection(session, 2, scouts.clone())
        .await;
    service.tick().await;
    assert_eq!(count_scouting().await, 0);

    let mut replies = Vec::new();
    while let Ok(message) = receiver.try_recv() {
        if let GameplayServerMessage::CommandAck {
            sequence, result, ..
        } = message
        {
            replies.push((sequence, result));
        }
    }
    assert_eq!(
        replies,
        [(1, CommandResult::Accepted), (2, CommandResult::Accepted)]
    );
}
