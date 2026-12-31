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
fn captain_pacify_is_owner_checked_and_leads_the_army() {
    use aoe_core::PlayerId;
    let (mut world, _) = aoe_simulation::GameWorld::default_with_village(Seed(7));
    let at = |x: i32| WorldPosition::new(x * 1024 + 512, 100 * 1024 + 512);
    let soldier = world
        .spawn_kind(PlayerId(0), aoe_simulation::UnitKind::Militia, at(100))
        .unwrap();
    let captain = world
        .spawn_kind(PlayerId(0), aoe_simulation::UnitKind::Captain, at(102))
        .unwrap();
    let action = |entity_id| PendingAction::CaptainPacify {
        entity_id,
        destination: at(140),
    };
    assert_eq!(
        apply(&mut world, PlayerId(1), action(captain)),
        CommandResult::RejectedNotOwner
    );
    assert!(matches!(
        apply(&mut world, PlayerId(0), action(soldier)),
        CommandResult::RejectedWrongUnitKind
    ));
    assert_eq!(
        apply(&mut world, PlayerId(0), action(captain)),
        CommandResult::Accepted
    );
    let start = world.unit(soldier).unwrap().position;
    // The Captain matches the militia's 0.9 tiles per second.
    let seconds = world.config().tick_hz;
    let mut progress = Vec::new();
    for tick in 1..=30 * seconds {
        world.advance();
        if tick % (5 * seconds) == 0 {
            let leader = world.unit(captain).unwrap();
            progress.push((
                world.unit(soldier).unwrap().position.x,
                leader.position.x,
                leader.moving,
            ));
        }
    }
    let (militia_x, captain_x, _) = progress[2];
    assert!(militia_x > start.x + 10 * 1024, "{progress:?}");
    assert!(captain_x > at(102).x + 10 * 1024, "{progress:?}");
    assert!(
        world.unit(captain).unwrap().position.x > 120 * 1024,
        "{progress:?}"
    );
}

#[test]
fn captain_train_and_mix_are_owner_checked_and_gate_recruiting() {
    use aoe_core::PlayerId;
    let (mut world, _) = aoe_simulation::GameWorld::default_with_village(Seed(7));
    let at = |x: i32| WorldPosition::new(x * 1024 + 512, 100 * 1024 + 512);
    let captain = world
        .spawn_kind(PlayerId(0), aoe_simulation::UnitKind::Captain, at(102))
        .unwrap();
    let train = |enabled| PendingAction::CaptainTraining {
        entity_id: captain,
        enabled,
    };
    let mix = |mix| PendingAction::CaptainMix {
        entity_id: captain,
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
    assert!(world.captain_status(captain).unwrap().training);
    assert_eq!(
        apply(&mut world, PlayerId(0), mix([0, 100, 0, 0, 0])),
        CommandResult::Accepted
    );
    assert_eq!(
        world.captain_status(captain).unwrap().mix,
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

#[test]
fn general_orders_require_ownership_and_reach_all_three_captains() {
    use aoe_core::{GeneralOrder, PlayerId};
    let (mut world, general) = aoe_simulation::GameWorld::general_demo(Seed(7)).unwrap();
    let action = PendingAction::General {
        entity_id: general,
        order: GeneralOrder::Move(WorldPosition::new(145 * 1024 + 512, 128 * 1024 + 512)),
    };
    assert_eq!(
        apply(&mut world, PlayerId(1), action.clone()),
        CommandResult::RejectedNotOwner
    );
    assert_eq!(
        apply(&mut world, PlayerId(0), action),
        CommandResult::Accepted
    );
    for _ in 0..50 {
        world.advance();
    }
    let status = world.general_status(general).unwrap();
    assert_eq!(status.armies.iter().flatten().count(), 3);
    for army in status.armies.into_iter().flatten() {
        assert!(army.soldiers > 0);
        assert!(world.unit(army.captain).unwrap().position.tile_floor().x > 108);
    }
}

#[test]
fn stopping_a_delegated_captain_through_the_server_keeps_him_on_hold() {
    use aoe_core::{ArmyState, GeneralOrder, PlayerId};
    let (mut world, general) = aoe_simulation::GameWorld::general_demo(Seed(7)).unwrap();
    let player = PlayerId(0);
    let order = PendingAction::General {
        entity_id: general,
        order: GeneralOrder::Move(WorldPosition::new(145 * 1024 + 512, 128 * 1024 + 512)),
    };
    let roster = |w: &aoe_simulation::GameWorld| w.general_status(general).unwrap().armies;
    let captain = roster(&world)[0].unwrap().captain;
    for stop in [
        PendingAction::Stop { entity_id: captain },
        PendingAction::StopSelection(vec![captain]),
    ] {
        assert_eq!(
            apply(&mut world, player, order.clone()),
            CommandResult::Accepted
        );
        for _ in 0..30 {
            world.advance();
        }
        assert_ne!(roster(&world)[0].unwrap().state, ArmyState::PlayerOrder);
        assert_eq!(apply(&mut world, player, stop), CommandResult::Accepted);
        for _ in 0..40 {
            world.advance();
        }
        assert_eq!(roster(&world)[0].unwrap().state, ArmyState::PlayerOrder);
        assert_ne!(roster(&world)[1].unwrap().state, ArmyState::PlayerOrder);
    }
}
