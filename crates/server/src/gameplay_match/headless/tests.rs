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

/// Gives its first economy decision to the reference and then sends nothing: what keeps
/// working is the realm itself, through the Stewards it set up.
#[derive(Debug)]
struct OneEconomyOrder(std::sync::atomic::AtomicBool);

impl aoe_ai::Candidate for OneEconomyOrder {
    fn name(&self) -> &'static str {
        "one-economy-order"
    }

    fn economy(&self, ctx: &mut aoe_ai::context::Context<'_>) -> aoe_ai::candidate::Decision {
        if self.0.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        aoe_ai::candidate::Reference.economy(ctx)
    }
}

#[tokio::test]
async fn a_seat_with_no_orders_whose_realm_keeps_working_is_not_idle() {
    static ONE: OneEconomyOrder = OneEconomyOrder(std::sync::atomic::AtomicBool::new(false));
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
    let quiet = aoe_ai::Config {
        strategy: &ONE,
        ..Default::default()
    };
    let game = HeadlessMatch::start_with_candidates(&plan, Some(&[quiet, Default::default()]))
        .await
        .unwrap();
    let hz = u64::from(game.gameplay().tick_hz().await);
    // Three one-minute windows: the first seat sends nothing after its first decision.
    let wall = std::time::Duration::from_secs(600);
    let result = game
        .play_to_result(hz * 60 * 3, 100, 1, 1_000_000, wall)
        .await;
    let delivered = game
        .gameplay()
        .inspect_scale_world(|world| {
            world
                .players()
                .map(|e| world.recent_deliveries(e.player).iter().sum::<u64>())
                .sum::<u64>()
        })
        .await;
    assert!(delivered > 0, "the realm gathered nothing: {delivered}");
    let outcome = result.map(|r| r.ended_at_tick);
    assert!(outcome.is_ok(), "a working realm was failed: {outcome:?}");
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

mod saved_starts {
    use super::super::*;
    use aoe_core::{PlayerId, TileCoord, TileRect, WorldPosition};
    use aoe_simulation::{
        Age, BuildingKind, StageBuilding, StageList, StagePlayer, StageUnit, Stockpile, UnitKind,
    };

    fn at(player: u16, kind: UnitKind, x: i32, y: i32) -> StageUnit {
        StageUnit {
            player: PlayerId(player),
            kind,
            position: WorldPosition::new(x * 1024 + 512, y * 1024 + 512),
        }
    }

    fn town(player: u16, x: i32, y: i32) -> StageBuilding {
        StageBuilding {
            player: PlayerId(player),
            kind: BuildingKind::TownCenter,
            footprint: TileRect::from_xywh(x, y, 4, 4),
        }
    }

    /// Players 0 and 1 have villages at (200,200) and (330,300) and armies that meet near
    /// (245,242); players 2 and 3 meet at `ford`.
    fn list(ford: TileCoord) -> StageList {
        let mut units = Vec::new();
        for i in 0..10 {
            units.push(at(0, UnitKind::Villager, 196 + i, 207));
            units.push(at(1, UnitKind::Villager, 326 + i % 5, 307));
        }
        for i in 0..6 {
            units.push(at(0, UnitKind::Champion, 240 + i, 240));
            units.push(at(1, UnitKind::Champion, 250 + i, 244));
            if i < 4 {
                units.push(at(2, UnitKind::Champion, ford.x - 4, ford.y + i));
                units.push(at(3, UnitKind::Champion, ford.x + 4, ford.y + i));
            }
        }
        StageList {
            version: aoe_simulation::STAGE_VERSION,
            tick: 1234,
            resources: None,
            players: (0..4)
                .map(|player| StagePlayer {
                    player: PlayerId(player),
                    age: Age::Feudal,
                    stockpile: Stockpile::default(),
                })
                .collect(),
            buildings: vec![town(0, 200, 200), town(1, 330, 300)],
            units,
        }
    }

    #[test]
    fn rules_pick_the_contested_window_the_village_and_a_wet_one() {
        let ford = TileCoord::new(400, 100);
        let list = list(ford);
        let none = |_: TileCoord| false;
        let battle = choose_challenge(&list, Challenge::Battle, 640, &none).unwrap();
        assert!(battle.contains(TileCoord::new(245, 242)) && battle.width() == 96);
        let economy = choose_challenge(&list, Challenge::Economy, 640, &none).unwrap();
        assert_eq!(economy, TileRect::from_xywh(168, 168, 64, 64));
        // Dry ground has no river window; a river column through the ford does.
        assert!(choose_challenge(&list, Challenge::River, 640, &none).is_none());
        let column = |tile: TileCoord| (tile.x - ford.x).abs() <= 2;
        let river = choose_challenge(&list, Challenge::River, 640, &column).unwrap();
        assert!(river.contains(ford));
        // The cut keeps what stands inside, in the cut's own tiles, and the players there.
        let cut = cut_list(&list, battle);
        assert_eq!(cut.tick, 1234);
        assert_eq!(
            HeadlessMatch::seat_players(&cut),
            [PlayerId(0), PlayerId(1)]
        );
        let corner = cut.units.iter().map(|u| u.position.x).min().unwrap();
        assert!((0..96 * 1024).contains(&corner));
        let cut = cut_list(&list, economy);
        assert_eq!(
            cut.buildings[0].footprint,
            TileRect::from_xywh(32, 32, 4, 4)
        );
    }

    /// A river tile of the fixture map, scanned coarsely.
    async fn a_river_tile(directory: &std::path::Path, hash: &str) -> TileCoord {
        let world = HeadlessMatch::bare_world(directory, hash).await.unwrap();
        let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
            panic!("a map terrain");
        };
        let side = world.config().width_tiles;
        let wet: Vec<TileCoord> = (60..side - 60)
            .step_by(4)
            .flat_map(|y| {
                (60..side - 60)
                    .step_by(4)
                    .map(move |x| TileCoord::new(x, y))
            })
            .filter(|tile| {
                matches!(
                    generator.water_at_with_cancel(*tile, &|| false),
                    Ok(Some(aoe_map::WaterKind::River))
                )
            })
            .collect();
        *wet.iter()
            .max_by_key(|a| {
                wet.iter()
                    .filter(|b| (a.x - b.x).abs() <= 40 && (a.y - b.y).abs() <= 40)
                    .count()
            })
            .expect("the 640 tile map has a river")
    }

    #[tokio::test]
    async fn the_four_starts_replay_identically_and_name_themselves() {
        let directory = tempfile::tempdir().unwrap();
        let hash = HeadlessMatch::store_square_package(directory.path(), 640, 3).unwrap();
        let ford = a_river_tile(directory.path(), &hash).await;
        let start = SavedStart {
            name: "fixture".into(),
            source_hash: "ab".repeat(32),
            map_hash: hash.clone(),
            list: list(ford),
        };
        let candidates: Vec<aoe_ai::Config> =
            vec![serde_json::from_str(r#"{"decision_hz":1}"#).unwrap()];
        for challenge in [
            None,
            Some(Challenge::Battle),
            Some(Challenge::River),
            Some(Challenge::Economy),
        ] {
            let mut runs = Vec::new();
            for _ in 0..2 {
                let started = HeadlessMatch::start_saved(
                    &start,
                    challenge,
                    directory.path(),
                    5,
                    &candidates,
                    false,
                )
                .await
                .unwrap();
                let wall = std::time::Duration::from_secs(60);
                let result = started
                    .game
                    .play_to_result(20, 10, 100, 1_000_000, wall)
                    .await
                    .unwrap();
                runs.push((
                    serde_json::to_value(&started.record).unwrap(),
                    serde_json::to_value(&result).unwrap(),
                    started.configs.len(),
                ));
            }
            assert_eq!(runs[0], runs[1], "{challenge:?} did not replay");
            let record = &runs[0].0;
            assert_eq!(record["name"], "fixture");
            assert_eq!(record["source_hash"], "ab".repeat(32));
            assert_eq!(record["map_hash"], hash);
            assert_eq!(record["tick"], 1234);
            let kind = if challenge.is_some() {
                "saved_cut"
            } else {
                "stage"
            };
            assert_eq!(record["kind"], kind);
            assert_eq!(record["rectangle"].is_object(), challenge.is_some());
            assert_eq!(record["challenge"].as_str(), challenge.map(Challenge::name));
            let seats = record["seat_players"].as_array().unwrap().len();
            assert_eq!(runs[0].2, seats);
            let want: Vec<usize> = (0..seats).step_by(2).collect();
            assert_eq!(
                serde_json::from_value::<Vec<usize>>(record["candidate_seats"].clone()).unwrap(),
                want
            );
        }
    }
}

#[tokio::test]
async fn a_game_nobody_watches_has_no_person_in_it_and_repeats_exactly() {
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
    let mut results = Vec::new();
    for unwatched in [false, true, true] {
        let game = HeadlessMatch::start(&plan).await.unwrap();
        if unwatched {
            game.gameplay().play_unwatched().await;
        }
        let played = game.play_to_result(3000, 600, 2, 100_000, std::time::Duration::from_secs(5));
        results.push(played.await.unwrap());
    }
    assert_eq!(results[1], results[2]);
    assert_ne!(
        results[0], results[1],
        "the simpler rules play another game"
    );
    let last = results[1].series.last().unwrap();
    assert_eq!(last.seats.len(), 2);
    assert!(last.seats.iter().all(|seat| seat.census["Villager"] > 3));
}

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
    let resume = |configs| HeadlessMatch::resume_recorded(&plan, configs, &save, &to);
    assert!(resume(&[]).await.is_err());
    let configs = [aoe_ai::Config::default(), aoe_ai::Config::default()];
    let game = resume(&configs).await.unwrap();
    assert_eq!(game.seats_now().await.0, 1);
    game.tick().await.unwrap();
    game.gameplay().finish_recording().await.unwrap();
    let film = std::fs::read_to_string(to.folder.join("orders.jsonl")).unwrap();
    assert!(film.contains("\"start_tick\":1"));
    assert!(film.contains("\"end\":{\"tick\":2}"));
}
