use super::*;

#[test]
fn garrison_orders_and_occupant_views_share_ownership_and_fog_rules() {
    use aoe_core::PlayerId;
    let (mut world, _) = aoe_simulation::GameWorld::default_with_village(Seed(7));
    let center = world.buildings().next().unwrap().id;
    let worker = world
        .units()
        .find(|u| u.kind == aoe_simulation::UnitKind::Villager)
        .unwrap()
        .id;
    assert_eq!(
        apply(
            &mut world,
            PlayerId(1),
            PendingAction::Garrison {
                entity_id: worker,
                building_id: center
            }
        ),
        CommandResult::RejectedNotOwner
    );
    assert_eq!(
        apply(
            &mut world,
            PlayerId(0),
            PendingAction::Garrison {
                entity_id: worker,
                building_id: center
            }
        ),
        CommandResult::Accepted
    );
    for _ in 0..400 {
        world.advance();
        if world.unit(worker).is_none() {
            break;
        }
    }
    assert!(world.unit(worker).is_none());
    let native = world.building(center).unwrap();
    let own = crate::gameplay::economy::wire_building_state(&native, Some(PlayerId(0)));
    let enemy = crate::gameplay::economy::wire_building_state(&native, Some(PlayerId(1)));
    assert_eq!(own.garrison[0].id, worker);
    let king = world.king(PlayerId(0)).unwrap().0;
    assert_eq!(own.garrison[1].id, king);
    assert_eq!(own.garrison[1].kind, aoe_protocol::UnitKind::King);
    assert!(own.flags.occupied());
    assert!(
        enemy.flags.occupied(),
        "observers see the flag without the roster"
    );
    assert!(
        enemy.garrison.is_empty(),
        "enemy memory never discloses occupants"
    );
    assert_eq!(
        apply(
            &mut world,
            PlayerId(1),
            PendingAction::Ungarrison {
                building_id: center,
                entity_id: None
            }
        ),
        CommandResult::RejectedNotOwner
    );
    assert_eq!(
        apply(
            &mut world,
            PlayerId(0),
            PendingAction::Ungarrison {
                building_id: center,
                entity_id: Some(worker)
            }
        ),
        CommandResult::Accepted
    );
    assert!(world.unit(worker).is_some());
    let capital = world.building(center).unwrap();
    assert!(
        crate::gameplay::economy::wire_building_state(&capital, Some(PlayerId(1)))
            .flags
            .occupied()
    );
    assert_eq!(
        apply(
            &mut world,
            PlayerId(0),
            PendingAction::Ungarrison {
                building_id: center,
                entity_id: Some(king)
            }
        ),
        CommandResult::Accepted
    );
    let empty = world.building(center).unwrap();
    assert!(
        !crate::gameplay::economy::wire_building_state(&empty, Some(PlayerId(1)))
            .flags
            .occupied()
    );
}

#[tokio::test]
async fn unload_selection_acknowledges_the_owned_hunter_and_skips_a_foreign_worker() {
    use crate::gameplay::SlotSetup;
    use aoe_core::{PlayerId, TileCoord};
    use aoe_simulation::{BehaviourScene, GameWorld};

    let (mut world, hunter) = GameWorld::behaviour_demo(Seed(7), BehaviourScene::Hunt).unwrap();
    let center = world.buildings().next().unwrap().id;
    let at = WorldPosition::from_tile_center(TileCoord::new(115, 115)).unwrap();
    let foreign = world.spawn_villager(PlayerId(1), at).unwrap();
    for _ in 0..600 {
        world.advance();
        if world.unit(hunter).unwrap().carried.is_some() {
            break;
        }
    }
    assert!(world.unit(hunter).unwrap().carried.is_some());
    let service = GameplayService::from_world_slots(
        world,
        vec![SlotSetup {
            player: PlayerId(0),
            primary_unit_id: hunter,
            human: true,
        }],
        None,
        None,
    );
    let (sender, mut receiver) = mpsc::channel(32);
    let (session, _) = service.register(None, sender).await;
    direct::dispatch(
        &service,
        session,
        aoe_protocol::GameplayClientMessage::DropOffSelectionOrder {
            sequence: 1,
            entity_ids: vec![foreign, hunter],
            building_id: center,
        },
    )
    .await;
    service.tick().await;
    let mut replies = Vec::new();
    while let Ok(message) = receiver.try_recv() {
        if let GameplayServerMessage::CommandAck {
            sequence, result, ..
        } = message
        {
            replies.push((sequence, result));
        }
    }
    assert_eq!(replies, [(1, CommandResult::Accepted)]);
    let mut world = service.world.write().await;
    for _ in 0..1500 {
        world.advance();
    }
    assert!(world.unit(hunter).unwrap().carried.is_none());
    assert_eq!(world.unit(foreign).unwrap().position, at);
}

#[tokio::test]
async fn ai_orders_its_soldier_to_raze_the_town_it_is_occupying() {
    use crate::gameplay::SlotSetup;
    use aoe_core::{PlayerId, TileCoord, WorldConfig};
    use aoe_sdk::{Order, program::Orders};
    use aoe_simulation::GameWorld;

    let ai = PlayerId(0);
    let enemy = PlayerId(1);
    let config = WorldConfig::new(128, 128, Seed(7)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let home = world.place_town_center(ai, TileCoord::new(20, 20)).unwrap();
    let town = world
        .place_town_center(enemy, TileCoord::new(80, 80))
        .unwrap();
    world.introduce(ai, enemy);
    let at = WorldPosition::from_tile_center(TileCoord::new(79, 81)).unwrap();
    let soldier = world.spawn_militia(ai, at).unwrap();
    let mut save = world.snapshot([0; 32]).unwrap();
    save.buildings.iter_mut().find(|b| b.id == town).unwrap().hp = 1;
    let mut world = GameWorld::new(config).unwrap();
    world.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    for _ in 0..2 * config.tick_hz {
        world.advance();
    }
    world.issue_attack(ai, soldier, town).unwrap();
    assert!(world.holds_fire(ai, town));
    let service = GameplayService::from_world_slots(
        world,
        vec![SlotSetup {
            player: ai,
            primary_unit_id: soldier,
            human: false,
        }],
        None,
        None,
    );
    let (sender, mut rx) = mpsc::channel(128);
    let (session, welcome) = service
        .join_slot(service.slots[0].token, sender)
        .await
        .unwrap();
    let mut mirror = aoe_sdk::Mirror::new(&welcome).unwrap();
    service
        .subscribe(
            session,
            1,
            aoe_core::TileRect::from_xywh(0, 0, 128, 128),
            true,
        )
        .await;
    let mut previous = 0;
    for _ in 0..2 {
        for _ in 0..config.tick_hz * 2 {
            service.tick().await;
            while let Ok(message) = rx.try_recv() {
                mirror.apply(message);
            }
        }
        let (side, progress) = mirror.world().building(town).unwrap().occupation().unwrap();
        assert_eq!(side, ai);
        assert!(progress > previous);
        previous = progress;
    }
    let mut orders = Orders::starting(1);
    for building in [home, town] {
        orders.send(Order::Raze {
            building,
            raze: true,
        });
    }
    for message in orders.finish().messages {
        service.dispatch_client_message(session, message).await;
    }
    service.tick().await;
    let mut replies = Vec::new();
    while let Ok(message) = rx.try_recv() {
        if let GameplayServerMessage::CommandAck {
            sequence, result, ..
        } = message
        {
            replies.push((sequence, result));
        }
    }
    assert_eq!(replies.len(), 2);
    assert_ne!(replies[0].1, CommandResult::Accepted);
    assert_eq!(replies[1], (2, CommandResult::Accepted));
    let mut world = service.world.write().await;
    for _ in 0..10 * config.tick_hz {
        world.advance();
    }
    assert!(world.building(town).is_none());
    assert_eq!(world.counters()["seats_razed"], 1);
}
