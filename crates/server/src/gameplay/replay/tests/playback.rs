use super::super::Marks;
use super::*;

use crate::{HeadlessMatch, HeadlessPlan};

/// Saves taken while a recorded game plays change nothing in it. It goes on from any of them, to its
/// last tick, and says that it is only nearly the recorded game; from its start it is exactly that.
#[tokio::test(flavor = "multi_thread")]
async fn a_recorded_game_goes_on_from_a_save_in_its_middle() {
    let maps = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(maps.path(), 128, 5).unwrap(),
        seats: 2,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: false,
        civilisations: None,
    };
    let mut ends = Vec::new();
    for saved in [false, true] {
        let to = RecordTo {
            folder: games.path().join(saved.to_string()),
            revision: "test".to_owned(),
            marks: Marks {
                reached_every: 10,
                hash_every: 50,
            },
        };
        let game = HeadlessMatch::start_recorded(&plan, None, None, &to)
            .await
            .unwrap();
        if saved {
            game.save_every(405, &to.folder).await.unwrap();
        }
        for _ in 0..1500 {
            game.tick().await.unwrap();
        }
        game.gameplay().finish_recording().await.unwrap();
        let world = game.gameplay().world.read().await;
        ends.push((world.tick(), world.canonical_hash()));
    }
    assert_eq!(ends[0], ends[1], "saving changes nothing");

    let folder = games.path().join("true");
    let from_save = |tick| GameplayService::from_save_of_recorded_game(&folder, maps.path(), tick);
    assert!(from_save(404).await.is_err(), "no save by then");
    for (asked, from) in [(405, 405), (1100, 810), (9000, 1215)] {
        let played = from_save(asked).await.unwrap();
        assert_eq!(played.world.read().await.tick().0, from);
        let state = played.playback().unwrap();
        assert!(state.from_save);
        assert_eq!(state.differs_at, Some(from));
        play_out(&played).await;
        let world = played.world.read().await;
        assert_eq!(world.tick(), ends[1].0);
        assert_eq!(world.players().count(), plan.seats);
    }
    let played = GameplayService::from_recorded_game(&folder, maps.path())
        .await
        .unwrap();
    let (sender, _messages) = tokio::sync::mpsc::channel(256);
    let (id, _) = played
        .register_access(crate::gameplay::Access::Spectate, sender)
        .await
        .unwrap();
    played
        .subscribe(id, 1, TileRect::from_xywh(10, 10, 32, 32), true)
        .await;
    assert!(!played.human_views.lock().unwrap().contains_key(&id));
    played.disconnect(id).await;
    play_out(&played).await;
    let state = played.playback().unwrap();
    assert_eq!((state.from_save, state.differs_at), (false, None));
    let world = played.world.read().await;
    assert_eq!((world.tick(), world.canonical_hash()), ends[1]);
}

async fn play_out(played: &GameplayService) {
    while let Clock::Step { .. } = played.clock().await {
        played.tick().await;
        played.check_playback().await;
    }
    assert!(played.playback().unwrap().ended);
}
