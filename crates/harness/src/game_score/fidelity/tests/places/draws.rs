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

#[test]
fn the_handoff_date_is_enough_to_rebuild_a_draw_without_private_film_notes() {
    let dir = tempfile::tempdir().unwrap();
    let stages = dir.path().join("stages");
    let moments = stages.join("moments");
    std::fs::create_dir_all(stages.join("league")).unwrap();
    std::fs::write(
        stages.join("league/night.json"),
        r#"{"night":"2026-12-29"}"#,
    )
    .unwrap();
    for tick in [1200, 36000] {
        let path = moments.join(format!("{tick}-0-0"));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("moment.save"), tick.to_string()).unwrap();
    }
    keep_night(&moments, 123, "map").unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("draws/night.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["night"], "2026-12-29");
    assert_eq!(manifest["files"].as_object().unwrap().len(), 2);
    assert!(!dir.path().join("draws/notes.jsonl").exists());
}

/// Run the producer and consumer scripts in separate workspaces, moving only
/// the ciphertext and the key between them, as Actions does.
fn transfer(source: &std::path::Path, name: &str) -> tempfile::TempDir {
    use std::{fs, process::Command};
    let temp = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    for (action, step, workspace) in [
        ("night-seal", "seal", source),
        ("night-open", "open", dest.path()),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../.github/actions/{action}/action.yml"));
        let text = fs::read_to_string(path).unwrap();
        let body = text.split_once(&format!("    - id: {step}\n")).unwrap().1;
        let script = body
            .split_once("      run: |\n")
            .unwrap()
            .1
            .split("\n    - ")
            .next()
            .unwrap();
        let home = tempfile::tempdir().unwrap();
        let result = Command::new("bash")
            .current_dir(workspace)
            .args(["-eo", "pipefail", "-c", script])
            .env("GNUPGHOME", home.path())
            .env("HANDOFF", name)
            .env("GITHUB_OUTPUT", temp.path().join("output"))
            .env("RUNNER_TEMP", temp.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{step}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        if step == "seal" {
            let sealed = temp.path().join("sealed");
            fs::create_dir(&sealed).unwrap();
            fs::rename(temp.path().join("night.gpg"), sealed.join("night.gpg")).unwrap();
        }
    }
    assert_eq!(
        fs::read_to_string(temp.path().join("output")).unwrap(),
        "found=true\n"
    );
    dest
}

#[test]
fn encrypted_checkpoint_and_draw_reopen_as_real_server_saves() {
    use std::fs;
    let maps = tempfile::tempdir().unwrap();
    let (world, content, _) = village(maps.path());
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: blake3::Hash::from_bytes(content).to_hex().to_string(),
        seats: 1,
        seed: 1,
        late_game_percent: None,
        record_orders: false,
        human: true,
    };
    let src = tempfile::tempdir().unwrap();
    let stages = src.path().join(".cache/benchmark/stages");
    games::runtime().unwrap().block_on(async {
        let (game, _) = HeadlessMatch::from_stage(&plan, &world.stage_list())
            .await
            .unwrap();
        for path in ["moments/1-0-0", "moments/2-0-0", "league/resume"] {
            game.tick().await.unwrap();
            let at = stages.join(path);
            game.gameplay()
                .save_moment(&at, Default::default())
                .await
                .unwrap();
            fs::write(at.join("about.json"), "private").unwrap();
        }
    });
    fs::write(
        stages.join("league/night.json"),
        r#"{"night":"2026-12-29"}"#,
    )
    .unwrap();
    fs::write(stages.join("league/result.json"), "{}").unwrap();
    fs::write(stages.join("early.json"), "private").unwrap();
    let leg = transfer(src.path(), "night-play-42-1-1-1");
    let received = leg.path().join(".cache/benchmark/stages");
    assert!(!received.join("early.json").exists());
    let check = |dir: std::path::PathBuf| {
        assert!(!dir.join("about.json").exists());
        let save = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|path| path.extension().is_some_and(|ext| ext == "save"))
            .unwrap();
        assert!(save.with_extension("statistics").is_dir());
        assert_eq!(games::save(&save).unwrap().map, plan.map_hash);
    };
    check(received.join("league/resume"));
    check(received.join("moments/1-0-0"));
    keep_night(&received.join("moments"), 42, &plan.map_hash).unwrap();
    let comparison = transfer(leg.path(), "fidelity-input-43-1");
    let draw = comparison.path().join(".cache/benchmark/draws");
    assert!(draw.join("night.json").is_file());
    check(draw.join("1-0-0"));
    check(draw.join("2-0-0"));
}
