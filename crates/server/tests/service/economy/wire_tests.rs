use super::*;
use aoe_core::EntityId;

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
