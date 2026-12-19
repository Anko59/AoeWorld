use super::{Options, run};

fn options(games: u32, seats: usize) -> Options {
    Options {
        cost: None,
        save_probes: false,
        probe_dir: std::path::PathBuf::new(),
        replay_probe: None,
        games,
        candidates: None,
        rotate: false,
        seats,
        side_tiles: 64,
        ticks: 10,
        sample_ticks: 10,
        seed: 1,
        workers: 1,
        out: std::env::temp_dir().join("ai-games-unused.jsonl"),
        packages: std::env::temp_dir().join("ai-games-unused"),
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
        "dbb3bce0d49ab5d180944db0083a39ee058adfc1067e86dbf6b395052ed96920"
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
