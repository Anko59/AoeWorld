use super::{HeadlessMatch, HeadlessPlan};

#[tokio::test]
async fn ai_seats_panicking_decision_fails_the_match() {
    let directory = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: directory.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(directory.path(), 128, 3).unwrap(),
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let game = HeadlessMatch::start(&plan).await.unwrap();
    let session = game.seats.lock().await.fail_first_decision();
    for cap in [100, 100, 0] {
        let error = game.play_to_result(cap, 10).await.unwrap_err().to_string();
        assert!(error.contains(&format!("seat {session}")), "{error}");
        assert!(error.contains("injected decision failure"), "{error}");
    }
}
