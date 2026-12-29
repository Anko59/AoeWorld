use super::*;

#[tokio::test]
async fn a_cold_order_waits_without_delaying_another_seat_or_the_tick() {
    use crate::gameplay::{GameplayService, SlotSetup};
    use aoe_core::{PlayerId, Seed, WorldConfig, WorldPosition};
    use aoe_protocol::{CommandResult, GameplayServerMessage};
    use aoe_simulation::GameWorld;
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(1)).unwrap()).unwrap();
    let first = world.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
    let second = world.spawn_unit(PlayerId(1), at(40, 40)).unwrap();
    let service = GameplayService::from_world_slots(
        world,
        vec![
            SlotSetup {
                player: PlayerId(0),
                primary_unit_id: first,
                human: true,
            },
            SlotSetup {
                player: PlayerId(1),
                primary_unit_id: second,
                human: false,
            },
        ],
        None,
        None,
    );
    let (tx_a, mut rx_a) = tokio::sync::mpsc::channel(64);
    let (tx_b, mut rx_b) = tokio::sync::mpsc::channel(64);
    let (a, _) = service.register(None, tx_a).await;
    let token = service.slot_infos().await[1].token;
    let (b, _) = service.join_slot(token, tx_b).await.unwrap();
    // A watched mover steps each tick. Keep the queue under test free
    // of view frames so the first reply must be the command receipt.
    service.human_views.lock().unwrap().insert(
        b,
        aoe_simulation::HumanView {
            player: PlayerId(1),
            region: aoe_core::TileRect::from_xywh(16, 16, 64, 64),
            unit_zoom: true,
        },
    );
    service.queue_move(a, 1, first, at(30, 20)).await;
    let ready = Arc::new(AtomicBool::new(false));
    service
        .sessions
        .lock()
        .await
        .get_mut(&a)
        .unwrap()
        .pending
        .front_mut()
        .unwrap()
        .prepared
        .push(ready.clone());
    service.queue_move(b, 1, second, at(50, 40)).await;
    for _ in 0..4 {
        service.tick().await;
    }
    assert_eq!(service.world.read().await.tick().0, 4);
    assert_eq!(
        service.world.read().await.unit(first).unwrap().position,
        at(20, 20)
    );
    assert_ne!(
        service.world.read().await.unit(second).unwrap().position,
        at(40, 40)
    );
    assert!(rx_a.try_recv().is_err());
    assert!(matches!(
        rx_b.try_recv().unwrap(),
        GameplayServerMessage::CommandAck {
            sequence: 1,
            result: CommandResult::Accepted,
            ..
        }
    ));
    ready.store(true, Ordering::Release);
    service.tick().await;
    assert!(matches!(
        rx_a.try_recv().unwrap(),
        GameplayServerMessage::CommandAck {
            sequence: 1,
            result: CommandResult::Accepted,
            ..
        }
    ));
    assert!(
        service
            .sessions
            .lock()
            .await
            .get(&a)
            .unwrap()
            .pending
            .is_empty()
    );
}

#[tokio::test]
async fn human_viewport_precedes_queued_background_and_has_reserved_admission() {
    let preparation = Preparation::default();
    let mut held = preparation
        .workers
        .clone()
        .acquire_many_owned(WORKERS as u32)
        .await
        .unwrap();
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut flags = Vec::new();
    for n in 0..MAX_PENDING {
        let order = order.clone();
        flags.push(
            preparation
                .launch((n as i32, 0), move |_| {
                    order.lock().unwrap().push(false);
                })
                .unwrap(),
        );
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let worker = preparation.clone();
    let seen = order.clone();
    let human = tokio::spawn(async move {
        worker
            .terrain(true, move || {
                seen.lock().unwrap().push(true);
                tx.send(()).unwrap();
            })
            .await
            .unwrap();
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while preparation.viewport_slots.available_permits() == MAX_PENDING {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    drop(held.split(1).unwrap());
    tokio::time::timeout(std::time::Duration::from_secs(5), rx)
        .await
        .unwrap()
        .unwrap();
    human.await.unwrap();
    assert_eq!(order.lock().unwrap().first(), Some(&true));
    drop(held);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while flags.iter().any(|flag| !flag.load(Ordering::Acquire)) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(order.lock().unwrap().len(), MAX_PENDING + 1);
}

#[tokio::test]
async fn retirement_releases_a_waiting_camera_while_both_jobs_are_running() {
    let queue = Preparation::default();
    let (ready, mut running) = tokio::sync::mpsc::unbounded_channel();
    let mut release = Vec::new();
    let mut results = Vec::new();
    for _ in 0..WORKERS {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        release.push(tx);
        let ready = ready.clone();
        results.push(
            queue
                .submit(false, move || {
                    ready.send(()).unwrap();
                    let _ = rx.recv_timeout(std::time::Duration::from_secs(5));
                })
                .unwrap(),
        );
    }
    for _ in 0..WORKERS {
        tokio::time::timeout(std::time::Duration::from_secs(5), running.recv())
            .await
            .unwrap()
            .unwrap();
    }
    let camera = queue.submit(true, || 5).unwrap();
    queue.close();
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), camera)
            .await
            .unwrap()
            .is_err()
    );
    drop(release);
    for done in results {
        done.await.unwrap();
    }
}
