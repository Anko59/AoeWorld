//! `aoe-harness game-states` end to end, on a small synthetic package: the long game saves three
//! states with the game's own save format, every state is loaded and played twice, and the game
//! score plays from the states that were kept (a few hundred ticks, three seats; the real thing
//! runs in CI, docs/scale/game-states.md).
use aoe_map::{MAP_SCHEMA_VERSION, MapPackage, MapRequest, Ratio};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn store_package(directory: &Path) -> String {
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_SCHEMA_VERSION, request, Vec::new()).expect("package");
    let hash = package.content_hash_hex();
    std::fs::write(
        directory.join(format!("{hash}.json")),
        serde_json::to_vec(&package).expect("package json"),
    )
    .expect("package written");
    hash
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

struct Setup {
    root: tempfile::TempDir,
    packages: PathBuf,
    states: PathBuf,
}

impl Setup {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("directory");
        let packages = root.path().join("packages");
        std::fs::create_dir(&packages).expect("package directory");
        store_package(&packages);
        let states = root.path().join("states");
        Self {
            root,
            packages,
            states,
        }
    }

    fn harness(&self, command: &str, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_aoe-harness"))
            .arg(command)
            .arg("--package-directory")
            .arg(&self.packages)
            .args(arguments)
            .env_remove("GITHUB_OUTPUT")
            .env_remove("GITHUB_STEP_SUMMARY")
            .current_dir(self.root.path())
            .output()
            .expect("the harness runs")
    }

    /// The long game, three states at ticks 40, 80 and 120, each checked over 30 ticks.
    fn long_game(&self, extra: &[&str]) -> Output {
        let states = self.states.to_str().expect("utf-8");
        let mut arguments = vec![
            "--out",
            states,
            "--seats",
            "3",
            "--workers",
            "1",
            "--ticks",
            "40,80,120",
            "--check-ticks",
            "30",
            "--wall-minutes",
            "5",
        ];
        arguments.extend(extra);
        self.harness("game-states", &arguments)
    }

    fn manifest(&self) -> Value {
        let text = std::fs::read_to_string(self.states.join("manifest.json")).expect("manifest");
        serde_json::from_str(&text).expect("json")
    }

    fn score(&self, arguments: &[&str]) -> (Output, Value) {
        let out = self.root.path().join("score.json");
        let _ = std::fs::remove_file(&out);
        let output = self.harness(
            "game-score",
            &[
                &[
                    "--states-directory",
                    self.states.to_str().expect("utf-8"),
                    "--seats",
                    "3",
                    "--out",
                    out.to_str().expect("utf-8"),
                ][..],
                arguments,
            ]
            .concat(),
        );
        let report = std::fs::read_to_string(&out)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        (output, report)
    }
}

fn scenario<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["scenarios"]
        .as_array()
        .and_then(|all| all.iter().find(|scenario| scenario["id"] == id))
        .unwrap_or_else(|| panic!("no scenario {id} in {report}"))
}

#[test]
fn the_long_game_saves_three_states_that_load_and_replay_and_the_game_score_plays_from_them() {
    let setup = Setup::new();
    let output = setup.long_game(&[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let manifest = setup.manifest();
    let entries = manifest["entries"].as_array().expect("entries");
    let moments: Vec<_> = entries
        .iter()
        .map(|entry| entry["moment"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(moments, ["early", "middle", "late"], "{manifest}");
    assert_eq!(manifest["dropped"].as_array().map(Vec::len), Some(0));
    for entry in entries {
        let id = entry["id"].as_str().expect("id");
        assert!(setup.states.join(format!("{id}.save")).is_file(), "{id}");
        assert!(entry["bytes"].as_u64().is_some_and(|bytes| bytes > 0));
        let description = &entry["description"];
        assert_eq!(description["seats"], 3);
        assert!(description["units"].as_u64().is_some_and(|units| units > 0));
        assert_eq!(entry["check"]["ticks"], 30);
        assert!(entry["check"]["fifty_ticks_ms"].is_u64(), "{entry}");
    }
    // The ticks are the moments asked for, the late one the latest.
    let ticks: Vec<u64> = entries
        .iter()
        .map(|entry| entry["description"]["tick"].as_u64().expect("tick"))
        .collect();
    assert_eq!(ticks, [40, 80, 120]);
    let text = stderr(&output);
    for expected in [
        "Game states (nightly long game)",
        "state-early: game time 0:04",
        "state-late: game time 0:12",
        "cache key `game-states-",
        "What the management layers did",
    ] {
        assert!(text.contains(expected), "{expected:?} is not in {text}");
    }

    // The game score plays one scenario per state: the same game at 1 and 2 workers.
    let (played, report) = setup.score(&["--scenario", "state-middle", "--workers", "1,2"]);
    assert!(played.status.success(), "{}", stderr(&played));
    let middle = scenario(&report, "state-middle");
    assert_eq!(middle["determinism"]["holds"], true, "{report}");
    assert_eq!(middle["start"]["kind"], "state");
    assert_eq!(middle["start"]["description"]["tick"], 80);
    assert_eq!(middle["seats"], 3);
    let whole = middle["windows"]
        .as_array()
        .and_then(|windows| windows.iter().find(|window| window["id"] == "whole"))
        .expect("whole");
    assert!(
        whole["service"]["size"]["units"]
            .as_u64()
            .is_some_and(|n| n > 0)
    );

    // The whole scenario: the window of 400 ticks after the warm-up reports order delays at the
    // ticks of the run, which a resumed state does not begin at 0.
    let (played, report) = setup.score(&["--scenario", "state-late", "--workers", "1"]);
    assert!(played.status.success(), "{}", stderr(&played));
    let window = scenario(&report, "state-late")["windows"]
        .as_array()
        .and_then(|windows| windows.iter().find(|window| window["id"] == "window"))
        .expect("the window of the scenario")
        .clone();
    assert!(
        window["service"]["arrival"]["orders_given"]
            .as_u64()
            .is_some_and(|n| n > 0)
    );
    assert!(
        window["service"]["arrival"]["order_to_arrival_ticks"]["p95"]
            .as_u64()
            .is_some_and(|ticks| ticks > 0),
        "no delay fell in the window: {window}"
    );

    // The pull request set plays every state beside the fresh game, all at once.
    let (played, report) = setup.score(&["--ticks", "60", "--workers", "1,2", "--parallel"]);
    assert!(played.status.success(), "{}", stderr(&played));
    let ids: Vec<_> = report["scenarios"]
        .as_array()
        .expect("scenarios")
        .iter()
        .map(|scenario| scenario["id"].as_str().unwrap_or("").to_owned())
        .collect();
    assert_eq!(
        ids,
        ["natural", "state-early", "state-middle", "state-late"]
    );
    for id in &ids {
        assert_eq!(scenario(&report, id)["determinism"]["holds"], true, "{id}");
    }
}

#[test]
fn a_state_that_does_not_load_is_not_kept_and_the_others_are() {
    let setup = Setup::new();
    let played = setup.long_game(&[]);
    assert!(played.status.success(), "{}", stderr(&played));
    let middle = setup.manifest()["entries"][1]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    std::fs::write(setup.states.join(format!("{middle}.save")), b"garbage").expect("corrupted");
    let states = setup.states.to_str().expect("utf-8");
    let checked = setup.harness(
        "game-states",
        &["--out", states, "--check-only", "--check-ticks", "30"],
    );
    assert!(checked.status.success(), "{}", stderr(&checked));
    let manifest = setup.manifest();
    let kept: Vec<_> = manifest["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|entry| entry["moment"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(kept, ["early", "late"], "{manifest}");
    assert_eq!(manifest["dropped"][0]["moment"], "middle");
    assert!(
        manifest["dropped"][0]["why"]
            .as_str()
            .is_some_and(|why| why.contains("the check failed")),
        "{manifest}"
    );
    assert!(
        !setup.states.join(format!("{middle}.save")).exists(),
        "the dropped state leaves the directory"
    );
    assert!(stderr(&checked).contains("state-middle is NOT kept"));
    // The scenarios of the kept states play; the dropped one is left out and says why.
    let (output, report) = setup.score(&["--ticks", "40", "--workers", "1"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).contains("state-middle is left out"));
    assert_eq!(report["scenarios"].as_array().map(Vec::len), Some(3));
}

#[test]
fn a_set_in_another_save_format_is_not_played_and_the_run_says_why() {
    let setup = Setup::new();
    let played = setup.long_game(&[]);
    assert!(played.status.success(), "{}", stderr(&played));
    let path = setup.states.join("manifest.json");
    let mut manifest = setup.manifest();
    let version = manifest["format"]["save"].as_u64().expect("save version");
    manifest["format"]["save"] = (version + 1).into();
    std::fs::write(&path, serde_json::to_vec(&manifest).expect("json")).expect("written");
    let (output, _) = setup.score(&["--scenario", "state-early", "--workers", "1"]);
    assert!(!output.status.success());
    let text = stderr(&output);
    assert!(
        text.contains("no game state for state-early") && text.contains("save format"),
        "{text}"
    );
    // The set of the pull request set is played without them, and the run says so.
    let (output, report) = setup.score(&["--ticks", "40", "--workers", "1"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(report["scenarios"].as_array().map(Vec::len), Some(1));
}

#[test]
fn without_a_map_the_long_game_says_so_and_ends_green() {
    let root = tempfile::tempdir().expect("directory");
    let output = Command::new(env!("CARGO_BIN_EXE_aoe-harness"))
        .args(["game-states", "--package-directory"])
        .arg(root.path().join("none"))
        .arg("--out")
        .arg(root.path().join("states"))
        .env_remove("GITHUB_OUTPUT")
        .current_dir(root.path())
        .output()
        .expect("the harness runs");
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("Map unavailable"),
        "{}",
        stderr(&output)
    );
    assert!(!root.path().join("states").join("manifest.json").exists());
}
