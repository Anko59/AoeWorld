use super::{HeadlessMatch, HeadlessPlan};

#[tokio::test]
async fn a_league_world_resumes_at_the_saved_tick_and_records_the_next_leg() {
    let dir = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: dir.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(dir.path(), 128, 3).unwrap(),
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let to = crate::replay::RecordTo {
        folder: dir.path().join("leg"),
        revision: "test".into(),
        marks: Default::default(),
    };
    let game = HeadlessMatch::start(&plan).await.unwrap();
    game.tick().await.unwrap();
    let saves = dir.path().join("saves");
    let card = game
        .gameplay()
        .save_game(saves.clone(), "t1".into())
        .await
        .unwrap();
    let save = saves.join(format!("{}.save", card.id));
    let resume =
        |configs, totals| HeadlessMatch::resume_recorded(&plan, configs, &save, totals, &to);
    assert!(resume(&[], vec![[0, 0]; 2]).await.is_err());
    let configs = [aoe_ai::Config::default(), aoe_ai::Config::default()];
    assert!(resume(&configs, Vec::new()).await.is_err());
    let game = resume(&configs, vec![[500, 0], [0, 500]]).await.unwrap();
    assert_eq!(game.seats_now().await.0, 1);
    let result = game
        .play_to_result(2, 1, 2, 100, std::time::Duration::from_secs(2))
        .await
        .unwrap();
    assert_eq!(result.series.len(), 2);
    for sample in result.series {
        assert_eq!(sample.seats[0].features["kills"], 500.0);
        assert_eq!(sample.seats[1].features["losses"], 500.0);
        assert!(sample.seats[0].closeness > sample.seats[1].closeness);
    }
    game.gameplay().finish_recording().await.unwrap();
    let film = std::fs::read_to_string(to.folder.join("orders.jsonl")).unwrap();
    assert!(film.contains("\"start_tick\":1"));
    assert!(film.contains("\"end\":{\"tick\":2}"));
}
