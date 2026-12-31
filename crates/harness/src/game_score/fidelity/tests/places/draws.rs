use super::*;
use crate::game_score::fidelity::{Options, draw, keep_night};
use aoe_server::{HeadlessMatch, HeadlessPlan};
use clap::Parser;

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    options: Options,
}

#[test]
fn a_completed_night_gives_reproducible_draws_and_rejects_a_replaced_save() {
    let maps = tempfile::tempdir().unwrap();
    let (world, content, _) = village(maps.path());
    let hash = blake3::Hash::from_bytes(content).to_hex().to_string();
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: hash.clone(),
        seats: 1,
        seed: 1,
        late_game_percent: None,
        record_orders: false,
        human: true,
        civilisations: None,
    };
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("stages/moments");
    let draws = temp.path().join("draws");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        temp.path().join("stages/notes.jsonl"),
        r#"{"night":"2026-12-28"}"#,
    )
    .unwrap();
    games::runtime().unwrap().block_on(async {
        let (game, _) = HeadlessMatch::from_stage(&plan, &world.stage_list())
            .await
            .unwrap();
        for tick in 1..=4 {
            game.tick().await.unwrap();
            let at = folder.join(format!("{tick}-0-0"));
            game.gameplay()
                .save_moment(&at, Default::default())
                .await
                .unwrap();
        }
    });
    keep_night(&folder, 42, &hash).unwrap();
    assert!(!folder.exists());
    let options = Args::try_parse_from(["test", "--nightly", "draws", "--scenario", "whole"])
        .unwrap()
        .options;
    let sample = || draw::select(&options, &draws, maps.path());
    let first = sample().unwrap();
    assert_eq!(first.whole.len(), 3);
    assert_eq!(first.night, "2026-12-28");
    assert_eq!(
        first.fingerprint().unwrap(),
        sample().unwrap().fingerprint().unwrap()
    );
    let ranked = temp.path().join("early.json");
    let cut = Some(TileRect::from_xywh(32, 32, 320, 320));
    let mut arena = play::bare(maps.path(), &hash, cut).unwrap();
    arena
        .initialize_village(PlayerId(0), field(&arena))
        .unwrap();
    let mut list = arena.stage_list();
    list.tick = 6000;
    let mut stored = serde_json::json!({
        "ai_game": true, "cut": cut, "place": "lend-0123456789abcdef-3-00",
        "package_hash": hash, "commit": "a".repeat(40),
        "stage":"early", "tick":6000, "list":list,
    });
    std::fs::write(&ranked, stored.to_string()).unwrap();
    let stage = games::list(&ranked).unwrap();
    games::runtime().unwrap().block_on(async {
        let game = games::resume(&stage.start, stage.cut, maps.path(), 1)
            .await
            .unwrap();
        game.tick().await.unwrap();
        let data = game.snapshot_bytes().await.unwrap();
        let restored = HeadlessMatch::from_snapshot(&plan, &data, stage.cut, None)
            .await
            .unwrap();
        let width = restored
            .gameplay()
            .inspect_scale_world(|world| world.config().width_tiles)
            .await;
        assert_eq!(width, 320);
    });
    let args = Args::try_parse_from([
        "test",
        "--nightly",
        "draws",
        "--scenario",
        "w1",
        "--minutes",
        "0",
        "--ranked",
        ranked.to_str().unwrap(),
    ])
    .unwrap();
    let mixed = draw::select(&args.options, &draws, maps.path()).unwrap();
    assert_eq!(mixed.whole.len(), 3);
    assert_ne!(mixed.fingerprint().unwrap(), first.fingerprint().unwrap());
    stored["ai_game"] = false.into();
    std::fs::write(&ranked, stored.to_string()).unwrap();
    assert!(draw::select(&args.options, &draws, maps.path()).is_err());
    std::fs::write(&first.whole[0], b"replaced").unwrap();
    assert!(sample().is_err());
}

#[test]
fn the_default_ai_seats_only_realms_with_a_unit_after_placement() {
    let maps = tempfile::tempdir().unwrap();
    let (world, content, _) = village(maps.path());
    let mut list = world.stage_list();
    let mut extra = list.players[0].clone();
    extra.player = PlayerId(1);
    list.players.push(extra);
    let mut lost = list.units[0].clone();
    lost.player = PlayerId(1);
    lost.kind = UnitKind::Villager;
    lost.position = WorldPosition::new(-1_000_000, -1_000_000);
    list.units.push(lost);
    assert_eq!(HeadlessMatch::seat_players(&list).len(), 2);
    let start = aoe_server::saved_start::SavedStart {
        list,
        name: "test".into(),
        source_hash: String::new(),
        map_hash: blake3::Hash::from_bytes(content).to_hex().to_string(),
    };
    games::runtime().unwrap().block_on(async {
        let game = games::resume(&start, None, maps.path(), 42).await.unwrap();
        assert_eq!(game.seats_now().await.1, [PlayerId(0)]);
        game.tick().await.unwrap();
    });
}
