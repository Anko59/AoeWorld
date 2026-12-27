mod bump;
mod issue;
mod quarantine;
mod revert;

use super::{Change, Lane, Rules, classify};

fn rules() -> Rules {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gates/lanes.json");
    Rules::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn lane(branch: &str, author: Option<&str>, paths: &[&str]) -> Lane {
    let paths: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
    classify(
        &rules(),
        &Change {
            branch,
            author,
            paths: &paths,
            ..Change::default()
        },
    )
    .lane
}

#[test]
fn the_committed_rules_parse_and_a_wrong_version_is_refused() {
    rules();
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gates/lanes.json"),
    )
    .unwrap()
    .replace("\"version\": 1", "\"version\": 2");
    assert!(Rules::parse(&text).unwrap_err().contains("version 2"));
}

#[test]
fn documentation_is_the_docs_lane_unless_it_holds_rules() {
    assert_eq!(
        lane("docs/x", None, &["docs/scale/game-score.md"]),
        Lane::Docs
    );
    assert_eq!(
        lane("docs/x", None, &["docs/site.md", "docs/ci-report.md"]),
        Lane::Docs
    );
    assert_eq!(lane("docs/x", None, &["docs/shipping.md"]), Lane::Harness);
    assert_eq!(lane("docs/x", None, &["docs/adr/0007-x.md"]), Lane::Harness);
    assert_eq!(
        lane("docs/x", None, &["docs/scale/AGENTS.md"]),
        Lane::Harness
    );
}

#[test]
fn one_file_outside_a_narrow_lane_takes_a_wider_one() {
    assert_eq!(
        lane("f", None, &["docs/site.md", "crates/simulation/src/lib.rs"]),
        Lane::Standard
    );
    assert_eq!(
        lane("f", None, &["docs/site.md", "crates/harness/src/main.rs"]),
        Lane::Harness
    );
    assert_eq!(lane("f", None, &["gates/flaky.json"]), Lane::Quarantine);
    assert_eq!(
        lane("f", None, &["gates/flaky.json", "gates/review.json"]),
        Lane::Harness
    );
    assert_eq!(
        lane("f", None, &["crates/simulation/src/lib.rs"]),
        Lane::Standard
    );
    assert_eq!(
        lane("f", None, &[]),
        Lane::Standard,
        "an empty change claims no narrow lane"
    );
}

#[test]
fn bumps_are_bot_or_agent_by_author_and_manifests_only() {
    let bump = ["Cargo.lock", "crates/client/Cargo.toml"];
    assert_eq!(
        lane("dependabot/x", Some("dependabot[bot]"), &bump),
        Lane::BotBump
    );
    assert_eq!(lane("bump", None, &bump), Lane::AgentBump);
    assert_eq!(lane("bump", Some("Anko59"), &bump), Lane::AgentBump);
    assert_eq!(
        lane(
            "dependabot/x",
            Some("dependabot[bot]"),
            &[".github/workflows/ci.yml"]
        ),
        Lane::Harness,
        "a workflow bump keeps the harness lane"
    );
    assert_eq!(
        lane("bump", None, &["Cargo.lock", "crates/client/src/lib.rs"]),
        Lane::Standard
    );
}

#[test]
fn an_experiment_branch_never_outranks_a_harness_path() {
    assert_eq!(
        lane("exp/x", None, &["crates/simulation/src/lib.rs"]),
        Lane::Experiment
    );
    assert_eq!(
        lane("exp/x", None, &["crates/harness/src/main.rs"]),
        Lane::Harness
    );
    assert_eq!(lane("experiment", None, &["docs/site.md"]), Lane::Docs);
}

#[test]
fn data_under_docs_and_manifests_under_harness_paths_take_no_narrow_lane() {
    assert_eq!(
        lane("d", None, &["docs/geodata/sources.json"]),
        Lane::Standard
    );
    assert_eq!(
        lane("b", None, &["crates/harness/Cargo.toml"]),
        Lane::Harness
    );
    assert_eq!(
        lane(
            "dependabot/x",
            Some("dependabot[bot]"),
            &["crates/harness/Cargo.toml"]
        ),
        Lane::Harness
    );
    for path in [".codex/config.toml", ".dsh/hooks.json", ".pi/settings.json"] {
        assert_eq!(lane("b", None, &[path]), Lane::Harness, "{path}");
    }
}

#[test]
fn every_path_the_registry_reviews_as_everything_is_a_harness_path() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gates/registry.json");
    let registry: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let everything = registry["suites"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "everything")
        .unwrap();
    for glob in everything["paths"].as_array().unwrap() {
        let glob = glob.as_str().unwrap();
        // A file that would sit under or at the glob.
        let example = glob.replace("**/", "x/").replace("**", "x.rs");
        assert_eq!(
            lane("b", None, &[example.as_str()]),
            Lane::Harness,
            "{glob} as {example}"
        );
    }
}

#[test]
fn the_line_names_the_lane_its_reason_and_that_review_is_unchanged() {
    let paths = vec!["docs/site.md".to_owned()];
    assert_eq!(
        super::line(Ok(rules()), "b", &paths),
        "lane: docs (only Markdown under docs/, outside the instruction files); review keeps the path floors of gates/review.json"
    );
    assert_eq!(
        super::line(Err("no file".into()), "b", &paths),
        "lane: not decided (no file)"
    );
}

#[test]
fn the_shipped_contributor_carries_the_harness_lane_or_keeps_standard() {
    let agent = crate::ship::Contributor {
        lane: "standard".into(),
        ..Default::default()
    };
    let docs = Ok(super::Decision {
        lane: Lane::Docs,
        reason: String::new(),
    });
    assert_eq!(super::with_lane(Some(&agent), &docs).unwrap().lane, "docs");
    let undecided = Err("bad rules".to_owned());
    assert_eq!(
        super::with_lane(Some(&agent), &undecided).unwrap().lane,
        "standard"
    );
    assert!(super::with_lane(None, &docs).is_none());
}

#[test]
fn game_code_is_under_the_game_folders_outside_harness_paths_and_manifests() {
    let rules = rules();
    for path in [
        "crates/simulation/src/game_movement.rs",
        "crates/client/src/lib.rs",
        "web/src/main.ts",
        "browser/nightly/game.js",
        "browser/tests/play.spec.ts",
    ] {
        assert!(rules.product(path), "{path}");
    }
    for path in [
        "browser/night/game/shoot.mjs",
        "crates/harness/src/lanes/mod.rs",
        "gates/benchmark/rows.json",
        "docs/planning.md",
        "Cargo.lock",
        "crates/simulation/Cargo.toml",
        "AGENTS.md",
        "README.md",
        "web/start/README.md",
    ] {
        assert!(!rules.product(path), "{path}");
    }
}
