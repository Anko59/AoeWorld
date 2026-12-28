mod corpus;
mod world;

use super::{Options, run};

pub(super) fn options(games: u32, seats: usize) -> Options {
    Options {
        build_pool: false,
        cost: None,
        save_probes: false,
        probe_dir: std::path::PathBuf::new(),
        replay_probe: None,
        games,
        source_package: None,
        cut: None,
        candidates: None,
        programs: None,
        no_pacts: false,
        civilisations: None,
        seat_civilisations: Vec::new(),
        study_trees: None,
        answer_seconds: 5.0,
        corpus: None,
        rotate: false,
        seats,
        side_tiles: 64,
        ticks: 10,
        sample_ticks: 10,
        seed: 1,
        workers: 1,
        out: std::env::temp_dir().join("ai-games-unused.jsonl"),
        record: None,
        save_every: None,
        note_every: None,
        save_to: None,
        events: None,
        unwatched: false,
        save_end: None,
        from_end: None,
        resume_world: Vec::new(),
        packages: std::env::temp_dir().join("ai-games-unused"),
        save: None,
        stage_list: None,
        challenge: None,
        budgets: Default::default(),
    }
}

#[test]
fn a_game_needs_two_seats_and_at_least_one_game() {
    assert!(run(options(0, 2)).is_err());
    assert!(run(options(1, 1)).is_err());
}

#[test]
fn paired_games_repeat_across_worker_counts() {
    // Each run owns its process-wide Rayon pool.
    const CHILD: &str = "AOE_AI_GAMES_TEST_DIR";
    if let Some(dir) = std::env::var_os(CHILD) {
        let dir = std::path::PathBuf::from(dir);
        let mut batch = options(1, 2);
        batch.candidates = Some(dir.join("seats.json"));
        batch.rotate = true;
        batch.workers = std::env::var("AOE_TEST_THREADS").unwrap().parse().unwrap();
        batch.out = dir.join(format!("{}.jsonl", batch.workers));
        batch.packages = dir.join("maps");
        batch.side_tiles = 128;
        batch.seed = 3;
        batch.ticks = 100;
        run(batch).unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    std::fs::write(
        dir.join("seats.json"),
        r#"[{"generals":0},{"decision_hz":1}]"#,
    )
    .unwrap();
    for workers in ["1", "4"] {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ai_games::tests::paired_games_repeat_across_worker_counts",
            ])
            .env(CHILD, dir)
            .env("AOE_TEST_THREADS", workers)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let lines = std::fs::read_to_string(dir.join("1.jsonl")).unwrap();
    assert_eq!(lines, std::fs::read_to_string(dir.join("4.jsonl")).unwrap());
    let games: Vec<serde_json::Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(games.len(), 2);
    assert_eq!(games[0]["seed"], 3);
    assert_eq!(games[1]["seed"], 3);
    assert_eq!(games[0]["map_hash"], games[1]["map_hash"]);
    let seats = &games[0]["candidates"];
    assert_eq!(seats[0]["decision_hz"], 2.0);
    assert_eq!(seats[1]["decision_hz"], 1.0);
    assert_ne!(seats[0]["hash"], seats[1]["hash"]);
    for i in 0..2 {
        assert_eq!(seats[i]["hash"].as_str().unwrap().len(), 64);
        assert_eq!(seats[i], games[1]["candidates"][1 - i]);
    }
}

#[test]
fn hashes_cover_resolved_strategy_settings() {
    let parse = |json| serde_json::from_str::<aoe_ai::Config>(json).unwrap();
    let baseline = super::Candidate::new(&aoe_ai::Config::default()).unwrap();
    assert_eq!(
        baseline.hash,
        super::Candidate::new(&parse(r#"{"decision_hz":2}"#))
            .unwrap()
            .hash
    );
    assert_ne!(
        baseline.hash,
        super::Candidate::new(&parse(r#"{"base_villagers":59}"#))
            .unwrap()
            .hash
    );
    assert!(super::Candidate::new(&parse(r#"{"decision_hz":0}"#)).is_err());
    assert!(serde_json::from_str::<aoe_ai::Config>(r#"{"decision_hzz":1}"#).is_err());
}

#[test]
fn zero_expansion_divisor_names_the_candidate_path() {
    let config = serde_json::from_str(r#"{"expand_workers_per_center":0}"#).unwrap();
    let error = super::Candidate::new(&config).err().unwrap().to_string();
    assert!(error.contains("$.expand_workers_per_center"), "{error}");
}

#[tokio::test]
async fn seat_limit_precedes_candidate_loading() {
    let mut batch = options(1, aoe_server::MAX_MATCH_SLOTS + 1);
    batch.candidates = Some("missing-candidates.json".into());
    let error = super::play_all(&batch).await.unwrap_err().to_string();
    assert!(
        error.contains(&aoe_server::MAX_MATCH_SLOTS.to_string()),
        "{error}"
    );
}

#[tokio::test]
async fn seat_limit_precedes_default_config_allocation() {
    // Allocating a Vec<Config> this large would panic with capacity overflow.
    let error = super::play_all(&options(1, usize::MAX)).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains(&aoe_server::MAX_MATCH_SLOTS.to_string())
    );
}

#[tokio::test]
async fn code_candidates_share_a_game_and_preserve_reference_records() {
    let dir = tempfile::tempdir().unwrap();
    let mut batch = options(1, 2);
    batch.packages = dir.path().join("maps");
    batch.side_tiles = 128;
    batch.ticks = 100;
    let reference = super::play_all(&batch).await.unwrap();
    assert_eq!(
        blake3::hash(reference[0].as_bytes()).to_hex().as_str(),
        "8fa6c7dab443dd1a78e3c1f5c13f34aaf1e49299e7e2e8d2dc0d37522df5e5d8"
    );

    let path = dir.path().join("seats.json");
    batch.candidates = Some(path.clone());
    std::fs::write(&path, r#"[{"code":"default"},{}]"#).unwrap();
    assert_eq!(super::play_all(&batch).await.unwrap(), reference);
    std::fs::write(&path, r#"[{"code":"hold"},{}]"#).unwrap();
    let mixed = super::play_all(&batch).await.unwrap();
    // Player ids are zero-based. Only the first seat ran Hold.
    assert_eq!(HOLD_SEATS.load(std::sync::atomic::Ordering::Relaxed), 1);
    let game: serde_json::Value = serde_json::from_str(&mixed[0]).unwrap();
    let seats = &game["candidates"];
    assert_eq!(seats[0]["code"], "hold");
    assert_eq!(seats[0]["hash"].as_str().unwrap().len(), 64);
    assert_ne!(seats[0]["hash"], seats[1]["hash"]);
    let original: serde_json::Value = serde_json::from_str(&reference[0]).unwrap();
    assert_eq!(seats[1], original["candidates"][1]);
    std::fs::write(&path, r#"[{"code":"missing"},{}]"#).unwrap();
    assert!(super::play_all(&batch).await.is_err());
}

#[derive(Debug)]
pub(super) struct Hold;

static HOLD_SEATS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

impl aoe_ai::Candidate for Hold {
    fn name(&self) -> &'static str {
        "hold"
    }

    fn commit_army(
        &self,
        ctx: &mut aoe_ai::context::Context<'_>,
        _army: &[aoe_ai::view::Unit],
    ) -> aoe_ai::candidate::Decision {
        HOLD_SEATS.fetch_or(
            1 << ctx.world.me().unwrap(),
            std::sync::atomic::Ordering::Relaxed,
        );
        Ok(())
    }
}

#[test]
fn registry_rejects_misspelled_config_and_hashes_code_with_settings() {
    assert!(super::registry::parse(br#"[{"code":"default","decision_hzz":1}]"#).is_err());
    let configs = super::registry::parse(
        br#"[{"code":"hold"},{"code":"hold","decision_hz":1},{"decision_hz":2,"code":"hold"}]"#,
    )
    .unwrap();
    let hashes: Vec<_> = configs
        .iter()
        .map(|config| super::Candidate::new(config).unwrap().hash)
        .collect();
    assert_eq!(hashes[0], hashes[2]);
    assert_ne!(hashes[0], hashes[1]);
}

#[derive(clap::Parser)]
struct Cli {
    #[command(flatten)]
    args: Options,
}

#[test]
fn cut_options_validate_source_and_bounds() {
    use clap::Parser;
    assert!(Cli::try_parse_from(["test", "--cut", "river20"]).is_err());
    assert!(Cli::try_parse_from(["test", "--cost", "reference", "--unwatched"]).is_err());
    let dir = tempfile::tempdir().unwrap();
    let hash = aoe_server::HeadlessMatch::store_square_package(dir.path(), 128, 3).unwrap();
    let path = dir.path().join(format!("{hash}.json"));
    let mut batch = options(1, 20);
    batch.source_package = Some(path.clone());
    batch.cut = Some("world".parse().unwrap());
    let world = super::cut::Cut::resolve(&batch).unwrap().unwrap();
    assert_eq!(
        world.rectangle,
        aoe_core::TileRect::from_xywh(0, 0, 128, 128)
    );
    batch.cut = Some("0,0,64,64".parse().unwrap());
    assert!(super::cut::Cut::resolve(&batch).is_ok());
    for cut in ["-1,2,64,64", "0,0,0,1", "1,0,128,100", "river20", "ffa50"] {
        batch.cut = Some(cut.parse().unwrap());
        assert!(super::cut::Cut::resolve(&batch).is_err());
    }
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_len(aoe_server::MAX_PACKAGE_BYTES + 1).unwrap();
    let error = super::cut::Cut::resolve(&batch).err().unwrap();
    assert!(error.to_string().contains("bounded regular file"));
}

#[test]
fn synthetic_cuts_repeat_across_workers() {
    compare_cuts(false);
}

#[test]
#[ignore = "requires the local 10000-tile world package"]
fn real_cuts_repeat_across_workers() {
    compare_cuts(true);
}

fn compare_cuts(real: bool) {
    use clap::Parser;
    use std::{path::PathBuf, process::Command};
    const CHILD: &str = "AOE_CUT_TEST_DIR";
    const WORLD: &str = "777372452a37866f5904b06d8864e3ee8e06e517414e03a8aefd32c969a4fb85";
    if let Some(dir) = std::env::var_os(CHILD) {
        let dir = PathBuf::from(dir);
        let workers = std::env::var("AOE_TEST_THREADS").unwrap();
        let seats = std::env::var("AOE_CUT_SEATS").unwrap();
        let source = if real {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../local-assets/map-packages")
                .join(format!("{WORLD}.json"))
        } else {
            let maps = dir.join("maps");
            std::fs::create_dir_all(&maps).unwrap();
            let hash = aoe_server::HeadlessMatch::store_square_package(&maps, 640, 3).unwrap();
            maps.join(format!("{hash}.json"))
        };
        let mut command = vec![
            "test",
            "--source-package",
            source.to_str().unwrap(),
            "--games",
            "1",
            "--workers",
            &workers,
            "--ticks",
            "10",
            "--cut",
        ];
        if real {
            command.push(if seats == "20" { "river20" } else { "ffa50" });
        } else {
            command.extend([
                if seats == "20" {
                    "64,96,320,288"
                } else {
                    "32,64,512,448"
                },
                "--seats",
                &seats,
            ]);
        }
        let mut batch = Cli::parse_from(command).args;
        assert_eq!(batch.seats.to_string(), seats);
        if !real && batch.seats == 20 {
            let path = dir.join("candidates.json");
            let mut entries = vec![serde_json::json!({}); batch.seats];
            entries[0] = serde_json::json!({"code": "hold"});
            std::fs::write(&path, serde_json::to_vec(&entries).unwrap()).unwrap();
            batch.candidates = Some(path);
        }
        batch.out = dir.join(format!("{seats}-{workers}.jsonl"));
        run(batch).unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for seats in [20, 50] {
        for workers in [1, 4] {
            let mut command = Command::new(std::env::current_exe().unwrap());
            if real {
                command.arg("--ignored");
            }
            let status = command
                .args([
                    "--exact",
                    std::thread::current().name().unwrap(),
                    "--nocapture",
                ])
                .env(CHILD, dir.path())
                .env("AOE_TEST_THREADS", workers.to_string())
                .env("AOE_CUT_SEATS", seats.to_string())
                .status()
                .unwrap();
            assert!(status.success());
        }
        let read = |workers| {
            std::fs::read_to_string(dir.path().join(format!("{seats}-{workers}.jsonl"))).unwrap()
        };
        let line = read(1);
        assert!(line == read(4));
        let game: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(game["cut"]["source_map_hash"], game["map_hash"]);
        if seats == 20 {
            if !real {
                assert_eq!(game["candidates"][0]["code"], "hold");
                assert!(game["candidates"][1].get("code").is_none());
            }
            assert!(game["cut"]["river_tiles"].as_u64().unwrap() > 0);
        }
        eprintln!("{}", game["cut"]);
        if real {
            assert_eq!(game["map_hash"], WORLD);
        }
        assert_eq!(game["result"]["ended_at_tick"], 10);
        assert_eq!(
            game["result"]["series"][0]["seats"]
                .as_array()
                .unwrap()
                .len(),
            seats
        );
        eprintln!(
            "{seats} seats, identical JSONL {}",
            blake3::hash(line.as_bytes())
        );
    }
}

/// A stage list taken from a short game, stored as `game-score` writes it beside `maps`
/// (the package directory holds packages only).
async fn stored_stage(dir: &std::path::Path) -> std::path::PathBuf {
    let maps = dir.join("maps");
    std::fs::create_dir_all(&maps).unwrap();
    let hash = aoe_server::HeadlessMatch::store_square_package(&maps, 128, 5).unwrap();
    let plan = aoe_server::HeadlessPlan {
        package_directory: maps,
        map_hash: hash.clone(),
        seats: 4,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let game = aoe_server::HeadlessMatch::start_on_region(&plan, None, None)
        .await
        .unwrap();
    let list = game
        .gameplay()
        .inspect_scale_world(|world| world.stage_list())
        .await;
    let stored = crate::game_score::stages::Stored {
        ai_game: true,
        place: "square".to_owned(),
        package_hash: hash,
        commit: "test".to_owned(),
        stage: "early".to_owned(),
        tick: list.tick,
        list,
    };
    let path = dir.join("early.json");
    std::fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
    path
}

#[tokio::test]
async fn stage_list_starts_repeat_and_name_their_candidate_seats() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("seats.json"), r#"[{"decision_hz":1}]"#).unwrap();
    let mut batch = options(1, 2);
    batch.stage_list = Some(stored_stage(dir.path()).await);
    batch.packages = dir.path().join("maps");
    batch.candidates = Some(dir.path().join("seats.json"));
    batch.rotate = true;
    let lines = super::play_all(&batch).await.unwrap();
    assert_eq!(super::play_all(&batch).await.unwrap(), lines);
    assert_eq!(lines.len(), 2);
    let seats: Vec<serde_json::Value> = lines
        .iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["start"].clone())
        .collect();
    assert_eq!(seats[0]["kind"], "stage");
    assert_eq!(seats[0]["name"], "early");
    assert_eq!(seats[0]["candidate_seats"], serde_json::json!([0, 2]));
    assert_eq!(seats[1]["candidate_seats"], serde_json::json!([1, 3]));
}

/// A real save (`AOE_AI_GAMES_SAVE`) on the local packages, whole and cut to each challenge,
/// twice each: `make test-ai-games-saves`.
#[tokio::test]
#[ignore = "requires a local save and its map package"]
async fn real_saved_starts_repeat() {
    let save = std::env::var("AOE_AI_GAMES_SAVE").expect("AOE_AI_GAMES_SAVE names a save");
    let mut batch = options(1, 2);
    batch.save = Some(save.into());
    batch.packages = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../local-assets/map-packages");
    batch.ticks = 20;
    for challenge in [None, Some("battle"), Some("river"), Some("economy")] {
        batch.challenge = challenge.map(|c| c.parse().unwrap());
        let lines = super::play_all(&batch).await.unwrap();
        assert_eq!(
            super::play_all(&batch).await.unwrap(),
            lines,
            "{challenge:?}"
        );
        eprintln!("{challenge:?}: {}", &lines[0][..lines[0].len().min(400)]);
    }
}

#[tokio::test]
async fn one_game_is_recorded_into_a_new_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut batch = options(1, 2);
    batch.packages = dir.path().join("maps");
    batch.side_tiles = 128;
    batch.ticks = 100;
    let folder = dir.path().join("game");
    batch.record = Some(folder.clone());
    super::record::check(&batch).unwrap();
    super::play_all(&batch).await.unwrap();
    let rows = std::fs::read_to_string(folder.join("orders.jsonl")).unwrap();
    assert!(rows.starts_with(r#"{"header":"#) && rows.contains(r#"{"end":"#));
    assert!(super::record::check(&batch).is_err(), "it is kept");
    batch.record = Some(dir.path().join("other"));
    batch.games = 2;
    assert!(super::record::check(&batch).is_err(), "one game a folder");
}

#[test]
fn study_roster_preserves_seat_order_and_requires_a_catalogue() {
    use clap::Parser;
    let base = [
        "test",
        "--programs",
        "seats.json",
        "--seat-civilisations",
        "8,3,8",
    ];
    assert!(Cli::try_parse_from(base).is_err());
    let cli =
        Cli::try_parse_from(base.into_iter().chain(["--civilisations", "pack.json"])).unwrap();
    assert_eq!(cli.args.seat_civilisations, [8, 3, 8]);
}
