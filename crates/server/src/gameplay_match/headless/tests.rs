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
}
