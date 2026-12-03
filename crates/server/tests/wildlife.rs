//! The real service and current binary wire, without a UI or a listening port.
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect};
use aoe_protocol::*;
use aoe_server::GameplayService;
use tokio::sync::mpsc;

fn drain(rx: &mut mpsc::Receiver<GameplayServerMessage>) -> Vec<GameplayServerMessage> {
    let mut messages = Vec::new();
    while let Ok(message) = rx.try_recv() {
        let bytes = encode_gameplay_server(&message).unwrap();
        messages.push(decode_gameplay_server(&bytes).unwrap());
    }
    messages
}

#[tokio::test]
async fn wildlife_hunting_scenario_over_the_wire() {
    let service = GameplayService::new(Seed(1));
    service.set_fog_disabled(true).await;
    let (tx, mut rx) = mpsc::channel(256);
    let (id, welcome) = service.register(None, tx).await;
    let GameplayServerMessage::Welcome { tick_hz, .. } = welcome else {
        panic!("welcome");
    };
    let region = TileRect::new(TileCoord::new(8000, 8000), TileCoord::new(8384, 8384));
    service.subscribe(id, 1, region, true).await;
    let initial = drain(&mut rx);
    let units = initial
        .iter()
        .find_map(|m| match m {
            GameplayServerMessage::Snapshot { units, .. } => Some(units),
            _ => None,
        })
        .unwrap();
    let initial_food = initial
        .iter()
        .find_map(|message| match message {
            GameplayServerMessage::Snapshot { players, .. } => {
                players.iter().find(|p| p.player == PlayerId(0))
            }
            _ => None,
        })
        .map(|p| {
            assert_eq!(p.food_upkeep_per_minute, 1, "only the scout is supplied");
            p.stockpile.food
        })
        .unwrap();
    let animals = initial
        .iter()
        .find_map(|m| match m {
            GameplayServerMessage::WildlifeState { animals, .. } => Some(animals),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        animals
            .iter()
            .filter(|a| a.kind == AnimalKind::Sheep)
            .count(),
        8
    );
    assert_eq!(
        animals
            .iter()
            .filter(|a| a.kind == AnimalKind::Boar)
            .count(),
        3
    );
    assert_eq!(
        animals
            .iter()
            .filter(|a| a.kind == AnimalKind::Deer)
            .count(),
        6
    );
    let worker = units
        .iter()
        .find(|u| u.kind == UnitKind::Villager)
        .unwrap()
        .id;
    let sheep = animals
        .iter()
        .find(|a| a.kind == AnimalKind::Sheep)
        .unwrap()
        .id;
    let order = GameplayClientMessage::HuntOrder {
        sequence: 1,
        unit_ids: vec![worker],
        animal_id: sheep,
    };
    let raw = encode_gameplay_client(&order).unwrap();
    let GameplayClientMessage::HuntOrder {
        sequence,
        unit_ids,
        animal_id,
    } = decode_gameplay_client(&raw).unwrap()
    else {
        unreachable!()
    };
    service.queue_hunt(id, sequence, unit_ids, animal_id).await;
    let mut log = vec![format!(
        "village: 8 sheep, 3 boar, 6 deer; food {initial_food}"
    )];
    let (mut owned, mut dead, mut gathered, mut delivered) = (false, false, false, false);
    let mut accepted = false;
    for tick in 1..=10_000 {
        service.tick().await;
        for message in drain(&mut rx) {
            match message {
                GameplayServerMessage::CommandAck {
                    sequence: 1,
                    result,
                    ..
                } => {
                    assert_eq!(result, CommandResult::Accepted);
                    accepted = true;
                    log.push(format!("tick {tick}: HuntOrder Accepted"));
                }
                GameplayServerMessage::WildlifeState { animals, .. } => {
                    // A harvested carcass leaves the world once its decay ends.
                    let Some(a) = animals.iter().find(|a| a.id == sheep) else {
                        assert!(dead, "the living sheep stays visible");
                        gathered = true;
                        continue;
                    };
                    if !owned && a.owner == Some(PlayerId(0)) {
                        owned = true;
                        log.push(format!("tick {tick}: sheep converts to player 0"));
                    }
                    if !dead && a.hp == 0 {
                        dead = true;
                        log.push(format!(
                            "tick {tick}: sheep slaughtered; carcass food {}",
                            a.food_remaining
                        ));
                    }
                    if dead && a.food_remaining == 0 {
                        gathered = true;
                    }
                }
                GameplayServerMessage::Tick {
                    tick: world_tick,
                    changed_players,
                    ..
                } => {
                    if let Some(p) = changed_players.iter().find(|p| p.player == PlayerId(0)) {
                        log.push(format!("tick {tick}: food {}", p.stockpile.food));
                        let scout_upkeep = (world_tick.0 / (u64::from(tick_hz) * 60)) as u32;
                        delivered = p.stockpile.food + scout_upkeep == initial_food + 100;
                    }
                }
                _ => {}
            }
        }
        if delivered {
            break;
        }
    }
    assert!(
        accepted && owned && dead && gathered && delivered,
        "accepted={accepted} owned={owned} dead={dead} gathered={gathered} delivered={delivered}; {log:?}"
    );
    // A second page orders through the same bounded command path.
    let (tx, mut observer) = mpsc::channel(16);
    let (second, _) = service.register(None, tx).await;
    service.queue_hunt(second, 1, vec![worker], sheep).await;
    assert!(drain(&mut observer).is_empty());
    service.queue_hunt(id, 1, vec![EntityId(0)], sheep).await;
    assert!(matches!(
        drain(&mut rx)[0],
        GameplayServerMessage::CommandAck {
            result: CommandResult::RejectedSequence,
            ..
        }
    ));
    service.resync(id, 2).await;
    // The carcass, slaughtered beside the Town Center, is exhausted; its
    // decay may already have removed it when the last load is delivered.
    assert!(drain(&mut rx).iter().any(|m| matches!(m, GameplayServerMessage::WildlifeState { revision: 2, animals, .. } if animals.iter().all(|a| a.id != sheep || a.food_remaining == 0))));
    log.push(
        "scenario PASS: carcass exhausted, 100 food delivered; resync and authority verified"
            .to_owned(),
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache/wildlife");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("scenario.log"), log.join("\n") + "\n").unwrap();
}

#[tokio::test]
async fn wildlife_subscription_replaces_the_region_and_a_full_queue_keeps_the_controller() {
    let service = GameplayService::new(Seed(1));
    service.set_fog_disabled(true).await;
    let (tx, mut rx) = mpsc::channel(16);
    let (id, _) = service.register(None, tx).await;
    service
        .subscribe(
            id,
            1,
            TileRect::new(TileCoord::new(8000, 8000), TileCoord::new(8384, 8384)),
            true,
        )
        .await;
    assert!(drain(&mut rx).iter().any(|m| matches!(m, GameplayServerMessage::WildlifeState { revision: 1, animals, .. } if animals.len() == 18)));
    service
        .subscribe(
            id,
            2,
            TileRect::new(TileCoord::new(1, 1), TileCoord::new(100, 100)),
            true,
        )
        .await;
    assert!(drain(&mut rx).iter().any(|m| matches!(m, GameplayServerMessage::WildlifeState { revision: 2, animals, .. } if animals.is_empty())));
    service.resync(id, 3).await;
    assert!(drain(&mut rx).iter().any(|m| matches!(m, GameplayServerMessage::WildlifeState { revision: 3, animals, .. } if animals.is_empty())));

    // One slot holds the snapshot, but not the animal replacement: the
    // page keeps its seat and the replacement waits for room.
    let service = GameplayService::new(Seed(1));
    let (tx, _blocked) = mpsc::channel(1);
    let (id, welcome) = service.register(None, tx).await;
    service
        .subscribe(
            id,
            1,
            TileRect::new(TileCoord::new(8000, 8000), TileCoord::new(8384, 8384)),
            true,
        )
        .await;
    let GameplayServerMessage::Welcome {
        resume_token: token,
        ..
    } = welcome
    else {
        panic!("welcome");
    };
    assert!(service.is_human_token(token));
    service
        .queue_hunt(id, 1, vec![EntityId(2)], EntityId(5))
        .await;
    service.tick().await;
}

#[tokio::test]
async fn a_military_hit_publishes_a_valid_retaliating_predator_in_the_same_tick() {
    for kind in [AnimalKind::Wolf, AnimalKind::Boar] {
        let service = GameplayService::new(Seed(1));
        let (tx, mut rx) = mpsc::channel(256);
        let (session, welcome) = service.register(None, tx).await;
        let GameplayServerMessage::Welcome { tick_hz, .. } = welcome else {
            panic!("welcome");
        };
        let region = TileRect::new(TileCoord::new(8000, 8000), TileCoord::new(8384, 8384));
        service.subscribe(session, 1, region, true).await;
        let initial = drain(&mut rx);
        let center = initial
            .iter()
            .find_map(|message| match message {
                GameplayServerMessage::Snapshot { buildings, .. } => buildings
                    .iter()
                    .find(|building| building.kind == BuildingKind::TownCenter)
                    .map(|building| {
                        TileCoord::new(
                            (building.footprint.min.x + building.footprint.max.x) / 2,
                            (building.footprint.min.y + building.footprint.max.y) / 2,
                        )
                    }),
                _ => None,
            })
            .expect("starting Town Center");
        let predator = |message| match message {
            GameplayServerMessage::WildlifeState { animals, .. } => {
                animals.into_iter().find(|a| a.kind == kind)
            }
            _ => None,
        };
        let mut target = initial.into_iter().find_map(predator);
        // The starting predators are outside LOS. Their direction is seeded per
        // village (natural starts), so the scout circles the village at 18 tiles
        // and discovers them through real movement before the combat order.
        let ring = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        'sweep: for (leg, (dx, dy)) in ring.into_iter().enumerate() {
            service
                .queue_move(
                    session,
                    1 + leg as u64,
                    EntityId(0),
                    aoe_core::WorldPosition::from_tile_center(TileCoord::new(
                        center.x + dx * 18,
                        center.y + dy * 18,
                    ))
                    .unwrap(),
                )
                .await;
            // 12.5 game seconds a leg, so the scout cuts the same corners at
            // any rate: one predator stands just inside the ring's corner.
            for _ in 0..25 * tick_hz / 2 {
                if target.is_some() {
                    break 'sweep;
                }
                service.tick().await;
                target = drain(&mut rx).into_iter().find_map(predator);
            }
        }
        let debug = if target.is_none() {
            service.subscribe(session, 99, region, true).await;
            drain(&mut rx)
                .into_iter()
                .filter_map(|m| match m {
                    GameplayServerMessage::Snapshot { units, .. } => Some(units),
                    _ => None,
                })
                .flatten()
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let target = target.unwrap_or_else(|| {
            panic!("scout must reveal the predator before attacking: {debug:?}")
        });
        service
            .queue_attack(session, 9, EntityId(0), target.id)
            .await;
        let mut hit = false;
        for _ in 0..2000 {
            service.tick().await;
            for message in drain(&mut rx) {
                if let GameplayServerMessage::CommandAck {
                    sequence: 9,
                    result,
                    ..
                } = &message
                {
                    assert_eq!(*result, CommandResult::Accepted);
                }
                if let GameplayServerMessage::WildlifeState { animals, .. } = message
                    && let Some(animal) = animals
                        .iter()
                        .find(|a| a.id == target.id && a.hp < target.hp)
                {
                    assert_eq!(animal.task, AnimalTask::Attacking);
                    assert_eq!(animal.target, Some(EntityId(0)));
                    hit = true;
                }
            }
            if hit {
                break;
            }
        }
        assert!(hit, "military attack never reached {kind:?}");
    }
}
