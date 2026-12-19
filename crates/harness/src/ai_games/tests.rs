use super::{Options, run};

fn options(games: u32, seats: usize) -> Options {
    Options {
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
