use crate::GameplayService;
use aoe_core::{Seed, WorldPosition};

#[tokio::test]
async fn replay_reproduces_recorded_orders_from_live_rust_seats() {
    use crate::gameplay_match::{ai_test_state, play_ai_seats};
    use std::time::Duration;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("live-ai.jsonl");
    let state = ai_test_state(7).await;
    let live = state.gameplay.read().await.clone();
    live.start_recording(&path, 120).await.unwrap();
    assert_eq!(play_ai_seats(&state, crate::AiRuntime::Rust).await, 2);
    assert_eq!(play_ai_seats(&state, crate::AiRuntime::Rust).await, 0);
    // Let the first order reach intake before running the remaining ticks as
    // fast as possible. The recorded tick of each order is authoritative.
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            // The first orders are the offices' settings, once the server seats them.
            if live.inspect_scale_world(|world| world.tick().0).await >= 100 {
                panic!("no live AI order entered the recording");
            }
            live.tick().await;
            if !live.ai_order_log().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    while live.inspect_scale_world(|world| world.tick().0).await < 120 {
        live.tick().await;
    }
    let recording = super::Recording::read(&path).unwrap();
    let perf = live.rust_ai_perf();
    assert!(perf["decisions"].as_u64().unwrap() > 0);
    for wait in ["feed", "chunk_waits", "join", "settle"] {
        assert_eq!(perf["tick_thread"][wait]["calls"].as_u64(), Some(0));
    }
    assert!(recording.ticks.iter().any(|tick| !tick.commands.is_empty()));
    assert!(
        live.ai_order_log()
            .iter()
            .any(|order| { order.result == aoe_protocol::CommandResult::Accepted })
    );

    let fresh = ai_test_state(7).await;
    let replay = fresh.gameplay.read().await.clone();
    assert_eq!(
        replay
            .inspect_scale_world(|world| world.canonical_hash())
            .await,
        recording.initial_hash
    );
    for tick in &recording.ticks {
        let hash = replay
            .replay_step(tick, super::ReplayCounting::Uncounted, &mut |_| {})
            .await
            .unwrap();
        assert_eq!(hash, tick.hash, "recorded tick {}", tick.tick);
    }
    assert!(replay.sessions.lock().await.is_empty());
}

#[tokio::test]
async fn saved_recording_waits_for_ai_without_resuming_an_ordinary_paused_match() {
    let directory = tempfile::tempdir().unwrap();
    let service = GameplayService::new(Seed(3));
    service.set_paused(true);
    service.recording_ai_ready();
    assert!(service.paused());
    service.set_paused(false);
    service
        .start_saved_recording(&directory.path().join("commands.jsonl"), 2)
        .await
        .unwrap();
    assert!(service.paused());
    service.recording_ai_ready();
    assert!(!service.paused());
    service.set_paused(true);
    service.recording_ai_ready();
    assert!(
        service.paused(),
        "readiness must resume the recording only once"
    );
}

#[tokio::test]
async fn replay_prepares_group_moves_and_applies_them_around_a_delete_in_order() {
    use aoe_core::{Formation, PlayerId, TileCoord};
    use aoe_simulation::UnitKind;

    let service = GameplayService::new(Seed(41));
    let player = PlayerId(0);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 20)).unwrap();
    let (tick, ids) = {
        let mut world = service.world.write().await;
        let ids = (20..22)
            .map(|x| world.spawn_kind(player, UnitKind::Militia, at(x)).unwrap())
            .collect::<Vec<_>>();
        (world.tick().0, ids)
    };
    let march = super::PendingAction::Formation {
        unit_ids: ids.clone(),
        formation: Formation::Line,
        destination: Some(at(60)),
        queued: false,
        attack_move: false,
    };
    let tick = super::RecordedTick {
        tick,
        commands: [
            march.clone(),
            super::PendingAction::Delete { entity_ids: ids },
            march,
        ]
        .into_iter()
        .map(|action| super::RecordedCommand { player, action })
        .collect(),
        views: Vec::new(),
        hash: [0; 32],
    };
    let mut timing = None;
    service
        .replay_step_using(&tick, &mut |t| timing = Some(t), || {
            Ok(super::timing::Probe::fixture())
        })
        .await
        .unwrap();
    let timing = timing.unwrap();
    assert_eq!(timing.commands["player:Formation:Accepted"].0, 1);
    assert_eq!(timing.commands["player:Delete:Accepted"].0, 1);
    assert_eq!(timing.refused.len(), 1);
    assert_eq!(
        timing.refused[0].2,
        "player:Formation:RejectedUnknownEntity"
    );
    assert!(
        timing
            .phases_instructions
            .get("order_prepare")
            .is_some_and(|&instructions| instructions > 0),
        "group move preparation should be measured before serial application"
    );
}

#[tokio::test]
async fn incomplete_recording_and_overwrite_are_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("commands.jsonl");
    let service = GameplayService::new(Seed(3));
    service.start_recording(&path, 2).await.unwrap();
    assert!(service.start_recording(&path, 2).await.is_err());
    assert!(
        GameplayService::new(Seed(3))
            .start_recording(&path, 2)
            .await
            .is_err()
    );
    service.tick().await;
    assert!(crate::replay::Recording::read(&path).is_err());
    service.tick().await;
    assert_eq!(
        crate::replay::Recording::read(&path).unwrap().ticks.len(),
        2
    );
}

#[tokio::test]
async fn replay_refuses_a_tick_gap_before_applying_commands() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("commands.jsonl");
    let live = GameplayService::new(Seed(19));
    live.start_recording(&path, 2).await.unwrap();
    live.tick().await;
    live.tick().await;
    let recording = crate::replay::Recording::read(&path).unwrap();
    let replay = GameplayService::new(Seed(19));
    assert!(
        replay
            .replay_step_using(&recording.ticks[1], &mut |_| {}, || Ok(
                super::timing::Probe::fixture()
            ))
            .await
            .is_err()
    );
    assert_eq!(replay.inspect_scale_world(|w| w.tick().0).await, 0);
}

#[tokio::test]
async fn negotiated_peace_replays_with_the_same_offer_ids_and_tick_hashes() {
    use aoe_core::{DealAction::*, DealTerms, PlayerId};
    use aoe_protocol::GameplayClientMessage::DealOrder;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deals.jsonl");
    async fn scene() -> (GameplayService, aoe_core::EntityId) {
        let game = GameplayService::diplomacy_demo(Seed(41), true).unwrap();
        game.set_paused(false);
        let town = game
            .world
            .write()
            .await
            .place_town_center(PlayerId(0), aoe_core::TileCoord::new(138, 144))
            .unwrap();
        (game, town)
    }
    let (live, town) = scene().await;
    live.start_recording(&path, 3).await.unwrap();
    let (a, _rx_a) = tokio::sync::mpsc::channel(16);
    let (b, _rx_b) = tokio::sync::mpsc::channel(16);
    let (a, _) = live.join_slot(live.slots[0].token, a).await.unwrap();
    let (b, _) = live.join_slot(live.slots[1].token, b).await.unwrap();
    let mut offer = DealTerms {
        truce_seconds: 60,
        ..Default::default()
    };
    offer.give.domains.push(town);
    let counter = DealTerms {
        want: offer.give.clone(),
        truce_seconds: 120,
        ..Default::default()
    };
    for (session, sequence, player, action) in [
        (a, 1, 1, Offer(offer)),
        (b, 1, 0, Offer(counter)),
        (a, 2, 1, Accept { offer: 2 }),
    ] {
        live.dispatch_client_message(
            session,
            DealOrder {
                sequence,
                player: PlayerId(player),
                action,
            },
        )
        .await;
        live.tick().await;
    }
    let recording = super::Recording::read(&path).unwrap();
    assert_eq!(recording.ticks.len(), 3);
    let (replay, same) = scene().await;
    assert_eq!(town, same);
    for tick in &recording.ticks {
        assert_eq!(tick.commands.len(), 1);
        let hash = replay
            .replay_step(tick, super::ReplayCounting::Uncounted, &mut |_| {})
            .await
            .unwrap();
        assert_eq!(hash, tick.hash);
    }
    for game in [live, replay] {
        let w = game.world.read().await;
        assert_eq!(w.deals_accepted(), 1);
        assert_eq!(w.building(town).unwrap().player, PlayerId(1));
        assert!(w.truce_until(PlayerId(0), PlayerId(1)).is_some());
    }
}
