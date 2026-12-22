use super::*;
use aoe_core::{EntityId, WorldPosition};
use aoe_protocol::UnitTask;

fn drain_without_holdings(rx: &mut Rx) -> Vec<GameplayServerMessage> {
    super::drain(rx)
        .into_iter()
        .filter(|m| !matches!(m, GameplayServerMessage::Holdings { .. }))
        .collect()
}
async fn controller() -> (GameplayService, u64, Rx, EntityId) {
    let service = GameplayService::new(Seed(1));
    let (tx, mut rx) = mpsc::channel(64);
    let (id, welcome) = service.register(None, tx).await;
    let GameplayServerMessage::Welcome {
        primary_unit_id, ..
    } = welcome
    else {
        panic!("controller")
    };
    service.subscribe(id, 1, village_view(), true).await;
    drain_without_holdings(&mut rx);
    (service, id, rx, primary_unit_id)
}

#[tokio::test]
async fn panning_keeps_owned_villagers_authoritative_for_selection_and_worker_counters() {
    let (service, id, mut rx, _) = controller().await;
    let distant = TileRect::new(TileCoord::new(64, 64), TileCoord::new(68, 68));
    service.subscribe(id, 2, distant, true).await;
    let GameplayServerMessage::Snapshot { units, .. } = rx.try_recv().unwrap() else {
        panic!("snapshot")
    };
    assert_eq!(
        units.len(),
        4,
        "the player's village survives camera panning"
    );
    assert!(
        units
            .iter()
            .all(|unit| !distant.contains(unit.position.tile_floor()))
    );
    let villager = units
        .iter()
        .find(|unit| unit.kind == UnitKind::Villager)
        .unwrap();
    let start = villager.position.tile_floor();
    let destination =
        WorldPosition::from_tile_center(TileCoord::new(start.x - 1, start.y)).unwrap();
    service.queue_move(id, 1, villager.id, destination).await;
    service.tick().await;
    assert!(drain_without_holdings(&mut rx).iter().any(|message| matches!(
        message, GameplayServerMessage::Tick { changed_units, removals, .. }
        if removals.is_empty() && changed_units.iter().any(|unit| unit.id == villager.id && unit.task == UnitTask::Moving)
    )));
}

#[tokio::test]
async fn economy_updates_reach_both_pages_and_resync_is_complete() {
    let (service, id, mut controller, _) = controller().await;
    let (tx, mut observer) = mpsc::channel(64);
    let (other, _) = service.register(None, tx).await;
    let region = village_view();
    service.subscribe(other, 1, region, true).await;
    let GameplayServerMessage::Snapshot { buildings, .. } = observer.try_recv().unwrap() else {
        panic!("snapshot")
    };
    service
        .queue_train(id, 1, buildings[0].id, UnitKind::Villager)
        .await;
    service.tick().await;
    let first = drain_without_holdings(&mut controller);
    let second = drain_without_holdings(&mut observer);
    for messages in [first, second] {
        assert!(messages.iter().any(|message| matches!(message, GameplayServerMessage::Tick { revision:1, changed_players, changed_buildings, .. } if changed_players[0].stockpile.food == 150 && changed_buildings[0].production_queue[0].progress_ticks == 1)));
    }
    service
        .queue_train(id, 2, buildings[0].id, UnitKind::Villager)
        .await;
    service.tick().await;
    // The producer accepts another prepaid unit. Resync must
    // include both paid entries, rather than the former population rejection.
    assert!(
        drain_without_holdings(&mut controller)
            .iter()
            .any(|message| matches!(
                message,
                GameplayServerMessage::CommandAck {
                    sequence: 2,
                    result: CommandResult::Accepted,
                    ..
                }
            ))
    );
    drain_without_holdings(&mut observer);
    service.resync(other, 2).await;
    assert!(drain_without_holdings(&mut observer).iter().any(|message| matches!(message, GameplayServerMessage::Snapshot { revision:2, units, players, buildings, .. } if units.len() == 4 && players[0].stockpile.food == 100 && buildings[0].production_queue.len() == 2 && buildings[0].production_queue[0].progress_ticks == 2 && buildings[0].production_queue[1].progress_ticks == 0)));
}

#[tokio::test]
async fn first_views_arrive_in_order_even_when_they_must_wait_for_room() {
    let service = GameplayService::new(Seed(1));
    // Two slots: the snapshot and wildlife fit while the sideband frames wait.
    let (tx, mut rx) = mpsc::channel(2);
    let (id, _) = service.register(None, tx).await;
    let region = village_view();
    service.subscribe(id, 1, region, true).await;
    let mut got = Vec::new();
    for _ in 0..200 {
        got.extend(drain_without_holdings(&mut rx));
        if got.len() >= 5 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(got.len(), 5, "every held-back frame is delivered");
    assert!(matches!(
        got[0],
        GameplayServerMessage::Snapshot { revision: 1, .. }
    ));
    assert!(matches!(
        got[1],
        GameplayServerMessage::WildlifeState { revision: 1, .. }
    ));
    assert!(matches!(&got[2], GameplayServerMessage::FogState(state) if state.revision == 1));
    assert!(matches!(
        got[3],
        GameplayServerMessage::Projectiles { revision: 1, .. }
    ));
    assert!(matches!(
        &got[4],
        GameplayServerMessage::Diplomacy(view) if view.revision == 1 && view.scoreboard.len() == 1
    ));
}

#[tokio::test]
async fn a_disconnected_session_cancels_its_waiting_subscription_worker() {
    let service = GameplayService::new(Seed(1));
    let (tx, mut old_rx) = mpsc::channel(1);
    let (old, _) = service.register(None, tx).await;
    service
        .subscribe(old, 1, TileRect::from_xywh(8000, 8000, 64, 64), true)
        .await;
    service.disconnect(old).await;
    tokio::task::yield_now().await;
    assert!(matches!(
        old_rx.try_recv(),
        Ok(GameplayServerMessage::Snapshot { .. })
    ));
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), old_rx.recv())
            .await
            .unwrap()
            .is_none(),
        "the old subscription worker must release its queued messages and sender"
    );
}

#[tokio::test]
async fn a_stalled_reader_gets_its_first_view_whole_and_then_only_the_last_one() {
    let service = GameplayService::new(Seed(1));
    let (tx, mut rx) = mpsc::channel(1);
    let (id, _) = service.register(None, tx).await;
    for revision in 1..=10 {
        service
            .subscribe(id, revision, TileRect::from_xywh(8000, 8000, 64, 64), true)
            .await;
    }
    // The view a frame belongs to must have been named before it.
    let (mut views, mut fogs, mut boundaries) = (Vec::new(), Vec::new(), Vec::new());
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while fogs.last() != Some(&10) {
            while let Ok(message) = rx.try_recv() {
                match message {
                    GameplayServerMessage::Snapshot { revision, .. } => {
                        views.push(("whole", revision));
                    }
                    GameplayServerMessage::ViewMoved { revision, .. } => {
                        views.push(("moved", revision));
                    }
                    GameplayServerMessage::Holdings { revision, .. } => {
                        assert_eq!(views.last().unwrap().1, revision);
                        boundaries.push(revision);
                    }
                    GameplayServerMessage::FogState(fog) => {
                        assert_eq!(views.last().unwrap().1, fog.revision);
                        fogs.push(fog.revision);
                    }
                    _ => {}
                }
            }
            service.tick().await;
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(views, [("whole", 1), ("moved", 10)]);
    assert_eq!(boundaries.first(), Some(&1));
}
