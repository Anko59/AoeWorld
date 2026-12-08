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
fn documentation_is_the_docs_lane_unless_it_holds_rules_or_a_plan() {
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
    assert_eq!(
        lane("docs/x", None, &["docs/plans/1600-cramped.md"]),
        Lane::Plan
    );
    // A plan beside anything else is not the plan lane.
    assert_eq!(
        lane(
            "docs/x",
            None,
            &["docs/plans/1600-cramped.md", "docs/site.md"]
        ),
        Lane::Standard
    );
    assert_eq!(
        lane("docs/x", None, &["docs/plans/sub/1600.md"]),
        Lane::Standard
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
fn an_experiment_branch_is_the_experiment_lane_whatever_it_touches() {
    assert_eq!(
        lane("exp/x", None, &["crates/harness/src/main.rs"]),
        Lane::Experiment
    );
    assert_eq!(lane("experiment", None, &["docs/site.md"]), Lane::Docs);
}

#[test]
fn the_line_names_the_lane_its_reason_and_that_review_is_unchanged() {
    let paths = vec!["docs/site.md".to_owned()];
    let decision = classify(
        &rules(),
        &Change {
            branch: "b",
            author: None,
            paths: &paths,
        },
    );
    assert_eq!(
        decision.line(),
        "lane: docs (only docs/, outside the instruction files and the plans); review keeps the path floors of gates/review.json"
    );
}
