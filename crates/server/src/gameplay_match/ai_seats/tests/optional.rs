use super::*;

#[tokio::test]
async fn a_pool_panic_hands_the_live_realm_to_todays_ai_and_changes_its_save() {
    use aoe_ai::levels::{Entry, Level, Play};
    use aoe_sdk::program::{Orders, Player};

    struct Broken;
    impl Player for Broken {
        fn decide(&mut self, _: &aoe_sdk::World, _: &[Event], _: &mut Orders) {
            panic!("test pool failure")
        }
    }
    static EXTRA: Entry = Entry {
        level: Level::Light,
        id: "tiny",
        name: "Tiny",
        family: Some("tiny"),
        rating: 1500.0,
        uncertainty: 10.0,
        play: Play::Pool {
            decision_hz: 0.5,
            make: || Box::new(Broken),
        },
    };
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    game.choose_ai(&[Some(&EXTRA), None]).await;
    assert_eq!(game.chosen_ai_ids()[0].as_deref(), Some("tiny"));
    assert_eq!(game.seat_ai(&state).await, 2);
    tokio::time::timeout(Duration::from_secs(60), async {
        while !game
            .ai_order_log()
            .iter()
            .any(|o| o.player == PlayerId(1) && o.result == CommandResult::Accepted)
        {
            game.tick().await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("replacement takes over");
    assert!(game.chosen_ai_ids().is_empty());
    let period =
        crate::gameplay::observation_period(game.tick_hz().await, AiConfig::default().decision_hz);
    let sessions = game.sessions.lock().await;
    assert!(
        sessions
            .values()
            .filter(|s| s.rust_ai)
            .all(|s| s.observation_period == period)
    );
}
