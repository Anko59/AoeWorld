use super::{HeadlessMatch, HeadlessPlan};

#[tokio::test]
async fn a_league_game_keeps_the_scripted_person_out_and_counts_combat_across_legs() {
    let dir = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: dir.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(dir.path(), 128, 3).unwrap(),
        seats: 3,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: true,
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
    let resume = |configs, totals| HeadlessMatch::resume_night(&plan, configs, &save, totals);
    assert!(resume(&[], vec![[0, 0]; 2]).await.is_err());
    let configs = [aoe_ai::Config::default(), aoe_ai::Config::default()];
    assert!(resume(&configs, Vec::new()).await.is_err());
    let game = resume(&configs, vec![[500, 0], [0, 500]]).await.unwrap();
    assert_eq!(game.seats_now().await.0, 1);
    for tick in 1..=2 {
        let result = game.league_sample().await;
        assert_eq!(result.ended_at_tick, tick);
        let sample = &result.series[0];
        assert_eq!(sample.seats.len(), 2);
        assert_eq!(sample.seats[0].player, 1);
        assert_eq!(sample.seats[1].player, 2);
        assert_eq!(sample.seats[0].features["kills"], 500.0);
        assert_eq!(sample.seats[1].features["losses"], 500.0);
        assert!(sample.seats[0].closeness > sample.seats[1].closeness);
        game.tick().await.unwrap();
    }
}
