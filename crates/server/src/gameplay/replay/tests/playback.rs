use super::super::Marks;
use super::*;
use crate::gameplay::Access;
use crate::{HeadlessMatch, HeadlessPlan};

/// Two AIs play a recorded game; its folder alone gives the same game again.
#[tokio::test(flavor = "multi_thread")]
async fn a_recorded_ai_game_plays_again_tick_for_tick() {
    let maps = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let folder = games.path().join("game");
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(maps.path(), 192, 5).unwrap(),
        seats: 2,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let marks = Marks {
        reached_every: 10,
        hash_every: 50,
    };
    let to = RecordTo {
        folder: folder.clone(),
        revision: "test".to_owned(),
        marks,
    };
    let cut = Some(TileRect::from_xywh(32, 32, 128, 128));
    let game = HeadlessMatch::start_recorded(&plan, None, cut, &to)
        .await
        .unwrap();
    for _ in 0..300 {
        game.tick().await.unwrap();
    }
    let service = game.gameplay();
    service.finish_recording().await.unwrap();
    let (tick, hash) = {
        let world = service.world.read().await;
        (world.tick(), world.canonical_hash())
    };
    let rows = std::fs::read_to_string(folder.join("orders.jsonl")).unwrap();
    assert!(rows.contains("orders"), "the AIs gave orders");

    let played = GameplayService::from_recorded_game(&folder, maps.path())
        .await
        .unwrap();
    while let Clock::Step { .. } = played.clock().await {
        // A pause while the clock waits: the same step is asked for again.
        assert!(matches!(played.clock().await, Clock::Step { .. }));
        played.tick().await;
        played.check_playback().await;
    }
    let state = played.playback().unwrap();
    assert!(state.ended);
    assert_eq!(state.differs_at, None);
    let world = played.world.read().await;
    assert_eq!((world.tick(), world.canonical_hash()), (tick, hash));
}

/// Nobody plays in a recording, so whoever watches it holds the clock, also
/// when a person played the game.
#[tokio::test(flavor = "multi_thread")]
async fn the_clock_of_a_persons_recorded_game_belongs_to_its_watchers() {
    let maps = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let folder = games.path().join("game");
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(maps.path(), 192, 5).unwrap(),
        seats: 2,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: true,
    };
    let to = RecordTo {
        folder: folder.clone(),
        revision: "test".to_owned(),
        marks: Marks::default(),
    };
    let game = HeadlessMatch::start_recorded(&plan, None, None, &to)
        .await
        .unwrap();
    let service = game.gameplay();
    service.finish_recording().await.unwrap();
    assert!(service.clock_is_a_persons().await);

    let played = GameplayService::from_recorded_game(&folder, maps.path())
        .await
        .unwrap();
    assert!(!played.clock_is_a_persons().await);
    assert!(played.may_spectate());
    let (sender, _told) = tokio::sync::mpsc::channel(8);
    let seated = played.register_access(Access::Hello(None), sender.clone());
    assert!(seated.await.is_err(), "nobody takes the recorded seat");
    let watching = played.register_access(Access::Spectate, sender);
    assert!(watching.await.is_ok());

    played.set_paused(true);
    assert!(played.stands());
    played.play_to(20);
    assert!(!played.stands(), "a paused game still goes to a minute");
    let restart = played.restart();
    assert!(
        restart.is_some() && played.restart().is_none(),
        "one at a time"
    );
}
