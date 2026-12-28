use super::super::Marks;
use super::*;
use crate::gameplay::Access;
use crate::{HeadlessMatch, HeadlessPlan};
use aoe_core::PlayerId;
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

/// A catalogue of two invented civilisations whose Scouts differ.
fn catalogue(folder: &Path) -> PathBuf {
    let civ = |id: u16, name: &str, hp: u16| {
        serde_json::json!({
            "id": id, "name": name, "era": "base", "emblem": format!("{}.png", "a".repeat(64)),
            "description": "Invented bonus", "starting_scout_id": null,
            "passive": [], "team": [], "age_passive": [[], [], []],
            "tree": [{"id": 448, "name": "Scout", "kind": "unit", "available": true}],
            "objects": {"448": {
                "unit_class": 12, "hp": hp, "los_hundredths": 600, "footprint_hundredths": [50, 50],
                "garrison": 0, "housing": 0, "enabled": true, "death_millis": null, "speed_hundredths": 134,
                "cost": {"food": 80, "wood": 0, "stone": 0, "gold": 0},
                "locations": [], "required_tech": null, "combat": null
            }},
            "research": {}
        })
    };
    let pack = serde_json::json!({
        "dat_blake3": "b".repeat(64),
        "civilisations": [civ(2, "Northlanders", 61), civ(4, "Riverfolk", 47)]
    });
    let path = folder.join("civilisations.json");
    std::fs::write(&path, pack.to_string()).unwrap();
    path
}

/// Two AIs play a recorded game, each with a civilisation; its folder alone
/// gives the same game again, civilisations included.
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
    let drawn = catalogue(games.path());
    let game = HeadlessMatch::start_recorded(&plan, None, cut, Some(&drawn), &to)
        .await
        .unwrap();
    for _ in 0..300 {
        game.tick().await.unwrap();
    }
    let service = game.gameplay();
    service.finish_recording().await.unwrap();
    let civilisations =
        |world: &GameWorld| [0, 1].map(|seat| world.civilisation_rules(PlayerId(seat)).cloned());
    let (tick, hash, played_with) = {
        let world = service.world.read().await;
        (world.tick(), world.canonical_hash(), civilisations(&world))
    };
    assert!(played_with.iter().all(Option::is_some));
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
    assert_eq!(civilisations(&world), played_with);
}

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
        let game = HeadlessMatch::start_recorded(&plan, None, None, None, &to)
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
    let game = HeadlessMatch::start_recorded(&plan, None, None, None, &to)
        .await
        .unwrap();
    let service = game.gameplay();
    assert!(matches!(
        service.spectator_access(true),
        Some(Access::Spectate)
    ));
    service.finish_recording().await.unwrap();
    assert!(service.clock_is_a_persons().await);

    let played = GameplayService::from_recorded_game(&folder, maps.path())
        .await
        .unwrap();
    assert!(!played.clock_is_a_persons().await);
    assert!(matches!(
        played.spectator_access(true),
        Some(Access::Spectate)
    ));
    assert!(played.open_to_all());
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

/// A game played on a part of a map lies on that part's ground: whoever asks
/// this server for the map while it plays gets the part, in the game's tiles.
#[tokio::test(flavor = "multi_thread")]
async fn watchers_of_a_game_on_a_part_of_a_map_get_the_ground_of_that_part() {
    let maps = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let folder = games.path().join("game");
    let hash = HeadlessMatch::store_square_package(maps.path(), 192, 5).unwrap();
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: hash.clone(),
        seats: 2,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let to = RecordTo {
        folder: folder.clone(),
        revision: "test".to_owned(),
        marks: Marks::default(),
    };
    let cut = TileRect::from_xywh(32, 32, 128, 128);
    let game = HeadlessMatch::start_recorded(&plan, None, Some(cut), None, &to)
        .await
        .unwrap();
    game.gameplay().finish_recording().await.unwrap();

    let state = crate::AppState::new(
        &crate::Config {
            bind: "127.0.0.1:0".parse().unwrap(),
            scenario: aoe_scenario::SMOKE,
            tick_hz: 20,
            asset_pack: None,
            map_package_directory: Some(maps.path().to_owned()),
            open_map_package: None,
            map_worker: None,
            geodata_cache_directory: ".cache/geodata".into(),
        },
        "recorded-part-test",
    )
    .unwrap();
    let served = async |x: i32, y: i32| {
        let key = crate::terrain_cache::Key {
            content_hash: hash.clone(),
            x,
            y,
        };
        crate::maps::terrain_chunk(&state, key, true).await.unwrap()
    };
    // The far corner of the part: no village's first look fetched it.
    let whole = served(3, 3).await;
    state.play_recorded_game(&folder, 0, false).await.unwrap();
    let part = served(3, 3).await;

    let played = state.gameplay.read().await.clone();
    let world = played.world.read().await;
    let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
        panic!("the game has a map");
    };
    let ground = generator
        .landscape_chunk_with_cancel(3, 3, &|| false)
        .unwrap();
    assert_eq!(part, aoe_map::CompactChunk::encode(&ground).unwrap());
    assert_ne!(part, whole, "a chunk kept for the whole map is not reused");
    assert_eq!(played.recorded_part(&[0; 32]), None, "another map is whole");
}

/// The close-ups of the nightly film: a save of a running match, shown for some seconds.
#[tokio::test(flavor = "multi_thread")]
async fn a_moment_of_a_match_plays_on_without_orders() {
    let maps = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let folder = games.path().join("moment");
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(maps.path(), 128, 5).unwrap(),
        seats: 2,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: true,
    };
    let game = HeadlessMatch::start(&plan).await.unwrap();
    for _ in 0..100 {
        game.tick().await.unwrap();
    }
    // Who lives in it: a save keeps no half step of a walker, so the hash may differ.
    let living = |world: &aoe_simulation::GameWorld| {
        let units: Vec<_> = world.units().map(|u| (u.id, u.player, u.hp)).collect();
        let buildings: Vec<_> = world.buildings().map(|b| (b.id, b.player, b.hp)).collect();
        (world.tick().0, units, buildings)
    };
    let service = game.gameplay();
    service
        .save_moment(&folder, service.seat_names())
        .await
        .unwrap();
    let saved = {
        let world = service.world.read().await;
        living(&world)
    };
    let start = saved.0;
    assert!(!saved.1.is_empty() && !saved.2.is_empty());
    let hz = service.tick_hz().await;
    // Made twice: a night that starts again finds its folder half done.
    for _ in 0..2 {
        GameplayService::record_moment(&folder, maps.path(), hz, 40)
            .await
            .unwrap();
    }
    let shown = GameplayService::from_recorded_game(&folder, maps.path())
        .await
        .unwrap();
    let world = shown.world.read().await;
    assert_eq!(living(&world), saved);
    assert!(
        !shown.clock_is_a_persons().await,
        "whoever watches may pause it"
    );
    let mut reader = super::super::game::GameReader::open(&folder).unwrap();
    for tick in start..start + 40 {
        let step = reader.step(tick).unwrap();
        assert!(step.is_ok_and(|step| step.commands.is_empty()));
    }
    assert!(reader.step(start + 40).unwrap().is_err(), "it ends there");
}

/// The later hours of the night are laid from a list, which leaves out who has fallen and tells no
/// name: its moments still show every realm under the name it started with.
#[tokio::test(flavor = "multi_thread")]
async fn a_moment_after_a_realm_fell_names_the_others_as_before() {
    let maps = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let folder = games.path().join("moment");
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(maps.path(), 128, 5).unwrap(),
        seats: 3,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: true,
    };
    let game = HeadlessMatch::start(&plan).await.unwrap();
    let list = |world: &aoe_simulation::GameWorld| world.stage_list();
    let mut list = game.gameplay().inspect_scale_world(list).await;
    list.units.retain(|unit| unit.player != PlayerId(1));
    let (later, _) = HeadlessMatch::from_stage(&plan, &list).await.unwrap();
    let service = later.gameplay();
    assert_eq!(service.slots.len(), 2);

    let names: BTreeMap<_, _> = (0..3)
        .map(|id| (PlayerId(id), format!("Realm {id}")))
        .collect();
    service.save_moment(&folder, names.clone()).await.unwrap();
    let hz = service.tick_hz().await;
    GameplayService::record_moment(&folder, maps.path(), hz, 5)
        .await
        .unwrap();
    let shown = GameplayService::from_recorded_game(&folder, maps.path())
        .await
        .unwrap();
    assert_eq!(shown.seat_names(), names);
    for slot in service.slots.iter() {
        let same = shown.slots.iter().find(|seat| seat.player == slot.player);
        assert_eq!(same.unwrap().primary_unit_id, slot.primary_unit_id);
    }
}
