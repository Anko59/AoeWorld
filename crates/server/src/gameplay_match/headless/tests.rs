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
        let error = game
            .play_to_result(cap, 10, 100, 100, std::time::Duration::from_secs(2))
            .await
            .unwrap_err()
            .to_string();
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
        // Limits far past the game, so only the SDK query ceiling can fail it.
        let wall = std::time::Duration::from_secs(60);
        let error = game
            .play_to_result(cap, 10, 100, 1_000_000, wall)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("SDK query ceiling"), "{error}");
    }
}

#[tokio::test]
async fn headless_limits_stop_silent_and_over_budget_games() {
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
    for (idle, decisions, seconds, reason) in [
        (0, 100, 2, "idle"),
        (100, 1, 2, "decision limit"),
        (100, 100, 0, "decision wall limit"),
    ] {
        let game = HeadlessMatch::start(&plan).await.unwrap();
        let error = game
            .play_to_result(
                100,
                100,
                idle,
                decisions,
                std::time::Duration::from_secs(seconds),
            )
            .await
            .unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
}

#[tokio::test]
async fn map_cut_uses_local_bounds_and_seeded_starts() {
    use aoe_core::TileRect;
    use aoe_simulation::BuildingKind;

    let directory = tempfile::tempdir().unwrap();
    let mut plan = HeadlessPlan {
        package_directory: directory.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(directory.path(), 256, 3).unwrap(),
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let mut layouts = Vec::new();
    for seed in [3, 4, 3] {
        plan.seed = seed;
        let rect = TileRect::from_xywh(29, 17, 128, 160);
        let game = HeadlessMatch::start_on_region(&plan, None, Some(rect))
            .await
            .unwrap();
        check_province_management(&game).await;
        let starts = game
            .gameplay()
            .inspect_scale_world(|world| {
                assert_eq!(world.config().width_tiles, rect.width());
                assert_eq!(world.config().height_tiles, rect.height());
                world
                    .buildings()
                    .filter(|b| b.kind == BuildingKind::TownCenter)
                    .map(|b| b.footprint)
                    .collect::<Vec<_>>()
            })
            .await;
        assert_eq!(starts.len(), 2);
        assert!(starts.iter().all(|r| r.valid(rect.width(), rect.height())));
        layouts.push(starts);
    }
    assert_eq!(layouts[0], layouts[2]);
    assert_ne!(layouts[0], layouts[1]);

    let atlas = directory
        .path()
        .join(aoe_map::ProvinceAtlas::file_name(&plan.map_hash));
    std::fs::remove_file(&atlas).unwrap();
    let rect = TileRect::from_xywh(29, 17, 128, 160);
    assert!(
        HeadlessMatch::start_on_region(&plan, None, Some(rect))
            .await
            .is_err()
    );
    assert!(!atlas.exists(), "cut startup baked the full source atlas");
}

async fn check_province_management(game: &HeadlessMatch) {
    use aoe_simulation::OfficeRank;

    // Let the AI realms' starting Stewards walk into their Town Centers.
    for _ in 0..10 {
        game.tick().await.unwrap();
    }
    let world = game.gameplay().world.read().await;
    let prefects = world
        .offices()
        .filter(|office| office.id.rank == OfficeRank::Prefect)
        .collect::<Vec<_>>();
    assert_eq!(prefects.len(), 2);
    for prefect in prefects {
        let steward = world.office(prefect.parent.unwrap()).unwrap();
        assert_eq!(steward.id.rank, OfficeRank::Steward);
        assert!(prefect.territory.province.is_some());
        assert_eq!(prefect.territory.province, steward.territory.province);
    }
}
