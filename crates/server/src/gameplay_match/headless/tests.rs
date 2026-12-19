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
        assert!(error.contains("divide by zero"), "{error}");
    }
}

#[derive(Debug)]
struct Greedy;

impl aoe_ai::Candidate for Greedy {
    fn name(&self) -> &'static str {
        "greedy"
    }

    fn landing(&self, ctx: &mut aoe_ai::context::Context<'_>) -> aoe_ai::candidate::Decision {
        for _ in 0..=aoe_ai::sdk_view::QUERY_LIMIT {
            std::hint::black_box(ctx.world.tick());
        }
        Ok(())
    }
}

#[tokio::test]
async fn ai_seats_query_breach_fails_game() {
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
    let greedy = aoe_ai::Config {
        strategy: &Greedy,
        ..Default::default()
    };
    let game = HeadlessMatch::start_with_candidates(&plan, Some(&[greedy, Default::default()]))
        .await
        .unwrap();
    for cap in [100, 0] {
        let error = game.play_to_result(cap, 10).await.unwrap_err().to_string();
        assert!(error.contains("SDK query ceiling"), "{error}");
    }
}
