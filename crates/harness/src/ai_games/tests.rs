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
        wall_seconds: 110,
        memory_mib: 2048,
        max_decisions: 1_000_000,
        idle_minutes: 2,
        faults: Vec::new(),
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
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    std::fs::write(
        dir.join("seats.json"),
        r#"[{"generals":0},{"decision_hz":1}]"#,
    )
    .unwrap();
    for workers in [1, 4] {
        let mut batch = options(1, 2);
        batch.candidates = Some(dir.join("seats.json"));
        batch.rotate = true;
        batch.workers = workers;
        batch.out = dir.join(format!("{workers}.jsonl"));
        batch.packages = dir.join("maps");
        batch.side_tiles = 128;
        batch.seed = 3;
        batch.ticks = 100;
        run(batch).unwrap();
    }
    let lines = std::fs::read_to_string(dir.join("1.jsonl")).unwrap();
    assert_eq!(lines, std::fs::read_to_string(dir.join("4.jsonl")).unwrap());
    let games: Vec<serde_json::Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(games.len(), 2);
    for game in &games {
        assert_eq!(game["outcome"], "tick_cap", "{game}");
    }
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

#[test]
fn seat_limit_precedes_candidate_loading() {
    let mut batch = options(1, aoe_server::MAX_MATCH_SLOTS + 1);
    batch.candidates = Some("missing-candidates.json".into());
    let error = super::play_all(&batch).unwrap_err().to_string();
    assert!(
        error.contains(&aoe_server::MAX_MATCH_SLOTS.to_string()),
        "{error}"
    );
}

#[test]
fn seat_limit_precedes_default_config_allocation() {
    // Allocating a Vec<Config> this large would panic with capacity overflow.
    let error = super::play_all(&options(1, usize::MAX)).unwrap_err();
    assert!(
        error
            .to_string()
            .contains(&aoe_server::MAX_MATCH_SLOTS.to_string())
    );
}

#[test]
fn code_candidates_share_a_game_and_preserve_reference_records() {
    let dir = tempfile::tempdir().unwrap();
    let mut batch = options(1, 2);
    batch.packages = dir.path().join("maps");
    batch.side_tiles = 128;
    batch.ticks = 100;
    batch.out = dir.path().join("games.jsonl");
    let reference = super::play_all(&batch).unwrap();
    assert_eq!(
        blake3::hash({
            let mut row: serde_json::Value = serde_json::from_str(&reference[0]).unwrap();
            row["revision"] = serde_json::Value::Null;
            row.to_string()
        }.as_bytes()).to_hex().as_str(),
        "dbb3bce0d49ab5d180944db0083a39ee058adfc1067e86dbf6b395052ed96920"
    );

    let path = dir.path().join("seats.json");
    batch.candidates = Some(path.clone());
    std::fs::write(&path, r#"[{"code":"default"},{}]"#).unwrap();
    assert_eq!(super::play_all(&batch).unwrap(), reference);
    std::fs::write(&path, r#"[{"code":"hold"},{}]"#).unwrap();
    let mixed = super::play_all(&batch).unwrap();

    let game: serde_json::Value = serde_json::from_str(&mixed[0]).unwrap();
    assert_eq!(game["outcome"], "tick_cap", "{game}");
    let seats = &game["candidates"];
    assert_eq!(seats[0]["code"], "hold");
    assert_eq!(seats[0]["hash"].as_str().unwrap().len(), 64);
    assert_ne!(seats[0]["hash"], seats[1]["hash"]);
    let original: serde_json::Value = serde_json::from_str(&reference[0]).unwrap();
    assert_eq!(seats[1], original["candidates"][1]);
    std::fs::write(&path, r#"[{"code":"missing"},{}]"#).unwrap();
    assert!(super::play_all(&batch).is_err());
}

// The strategy runs in the child, so inspect its process-local counter there.
pub(super) fn check_strategy(game: &super::Game) {
    if game.candidates[0].code.as_deref() == Some("hold") {
        assert_eq!(HOLD_SEATS.load(std::sync::atomic::Ordering::Relaxed), 1);
    }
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
    assert!(super::registry::parse(r#"{"code":"default","decision_hzz":1}"#).is_err());
    let configs = [
        r#"{"code":"hold"}"#,
        r#"{"code":"hold","decision_hz":1}"#,
        r#"{"decision_hz":2,"code":"hold"}"#,
    ]
    .map(|raw| super::registry::parse(raw).unwrap());
    let hashes: Vec<_> = configs
        .iter()
        .map(|config| super::Candidate::new(config).unwrap().hash)
        .collect();
    assert_eq!(hashes[0], hashes[2]);
    assert_ne!(hashes[0], hashes[1]);
}

#[test]
fn failures_are_bounded_and_do_not_stop_the_batch() {
    let dir = tempfile::tempdir().unwrap();
    let mut batch = options(4, 2);
    batch.packages = dir.path().join("maps");
    batch.out = dir.path().join("results");
    batch.side_tiles = 128;
    batch.workers = 2;
    batch.ticks = 600;
    batch.sample_ticks = 600;
    batch.idle_minutes = 1;
    batch.faults = vec!["crash", "hang", "idle"];
    let start = std::time::Instant::now();
    run(batch.clone()).unwrap();
    assert!(start.elapsed().as_secs() < 120);
    let lines = std::fs::read_to_string(batch.out).unwrap();
    assert_eq!(lines.lines().count(), 4);
    for (i, line) in lines.lines().enumerate() {
        let row: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(row["game"], i);
        assert_eq!(row["seed"], i + 1);
        assert_eq!(row["revision"].as_str().unwrap().len(), 40);
        assert_eq!(row["rules_version"], 1);
        assert_eq!(row["seats"], 2);
        for seat in 0..2 {
            assert_eq!(row["candidates"][seat]["hash"].as_str().unwrap().len(), 64);
        }
        if i < 3 {
            assert_eq!(row["outcome"], "failed");
            assert!(
                row["reason"].as_str().unwrap().contains(batch.faults[i]),
                "{line}"
            );
            assert!(row["result"].is_null());
        } else {
            assert_eq!(row["outcome"], "tick_cap", "{line}");
            assert_eq!(row["result"]["ended_at_tick"], 600);
        }
    }
}

// Unit tests re-exec libtest instead of clap, entering the same child function.
#[test]
fn game_child() {
    if let Some(path) = std::env::var_os("AOE_GAME_REQUEST") {
        println!();
        super::run_child(std::path::Path::new(&path)).unwrap();
    }
}

pub(super) fn configure(game: &mut super::Game, wall: std::time::Duration) -> std::time::Duration {
    match game.fault.as_str() {
        "hang" => return std::time::Duration::from_secs(2),
        "idle" => {
            for (config, candidate) in game.configs.iter_mut().zip(&mut game.candidates) {
                *config = serde_json::from_str(r#"{"orders_per_decision":0}"#).unwrap();
                *candidate =
                    super::Candidate::new(&serde_json::from_str(config.get()).unwrap()).unwrap();
            }
        }
        _ => {}
    }
    wall
}

pub(super) fn inject(game: &super::Game) {
    use nix::sys::resource::{Resource, getrlimit};
    let bytes = u64::from(game.memory_mib) << 20;
    assert_eq!(getrlimit(Resource::RLIMIT_AS).unwrap(), (bytes, bytes));
    match game.fault.as_str() {
        "crash" => std::process::abort(),
        "hang" => std::thread::sleep(std::time::Duration::from_secs(180)),
        _ => {}
    }
}
