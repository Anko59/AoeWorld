//! A stub proposer's code candidate gets an idea record, is built (stub build command,
//! timed) and plays fixed paired seeds with the real `ai-games` path (#2386).
use std::process::Command;

#[test]
fn a_stub_proposer_gets_an_idea_record_a_build_time_and_paired_games() {
    let dir = tempfile::tempdir().unwrap();
    let candidates = dir.path().join("candidates");
    // An earlier proposal that does not build stays on disk but is not compiled again.
    std::fs::create_dir_all(&candidates).unwrap();
    std::fs::write(candidates.join("old_broken.rs"), "this is not Rust").unwrap();
    let proposer = "printf 'pub static CANDIDATE: u8 = 0;\\n' > \"$AOE_EVOLVE_DIR/stub_hold.rs\"; \
        echo '{\"name\":\"stub_hold\",\"module\":\"commit_army\",\"idea\":\"never commit the army\",\"predicted\":{\"waste\":\"higher\"},\"falsify\":[\"paired seeds\"]}'";
    let output = Command::new(env!("CARGO_BIN_EXE_aoe-harness"))
        .arg("ai-evolve")
        .args([
            "--proposer",
            proposer,
            "--id",
            "stub-1",
            "--parent",
            "default",
        ])
        .arg("--candidate-dir")
        .arg(&candidates)
        .arg("--records")
        .arg(dir.path().join("records"))
        .args(["--build", "true", "--play-as", "default"])
        .arg("--harness-bin")
        .arg(env!("CARGO_BIN_EXE_aoe-harness"))
        .args(["--games", "2", "--seed", "5", "--side-tiles", "64"])
        .args(["--ticks", "20", "--sample-ticks", "10"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let record = dir.path().join("records/stub-1");
    let idea: serde_json::Value =
        serde_json::from_slice(&std::fs::read(record.join("idea.json")).unwrap()).unwrap();
    assert_eq!(idea["id"], "stub-1");
    assert_eq!(idea["parent"], "default");
    assert_eq!(idea["module"], "commit_army");
    assert_eq!(idea["idea"], "never commit the army");
    assert_eq!(idea["predicted"]["waste"], "higher");
    assert_eq!(idea["falsify"][0], "paired seeds");
    assert_eq!(idea["source_hash"].as_str().unwrap().len(), 64);
    assert!(idea["build_ms"].is_u64());
    assert_eq!(idea["games"], 4);
    let games = std::fs::read_to_string(record.join("games.jsonl")).unwrap();
    let seeds: Vec<u64> = games
        .lines()
        .map(|l| {
            serde_json::from_str::<serde_json::Value>(l).unwrap()["seed"]
                .as_u64()
                .unwrap()
        })
        .collect();
    assert_eq!(seeds, [5, 5, 6, 6]);
    let registry = std::fs::read_to_string(candidates.join("mod.rs")).unwrap();
    assert!(registry.contains(r#"("stub_hold", &stub_hold::CANDIDATE)"#));
    assert!(!registry.contains("old_broken"));
}
