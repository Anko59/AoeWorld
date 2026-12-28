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
    std::fs::write(&first.whole[0], b"replaced").unwrap();
    assert!(sample().is_err());
}
