//! What the CI jobs do not repeat: the setup a job does not use, and the job a step can replace.
use super::job_mapping::workflow_job as job;

pub(super) fn read(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[test]
fn only_the_release_build_runs_make_bootstrap() {
    // `make bootstrap` builds the browser image and installs the npm packages
    // whether or not a job opens a browser, and installs git hooks nobody
    // runs in CI. Each goal builds the images it needs as prerequisites.
    let workflow = read(".github/workflows/ci.yml");
    assert_eq!(workflow.matches("make bootstrap").count(), 1);
    assert!(job(&workflow, "dev-artifacts").contains("run: make bootstrap"));
}

#[test]
fn goals_that_run_in_an_image_build_it_themselves() {
    let makefile = read("make/profiling.mk");
    let head = makefile
        .lines()
        .find(|line| line.starts_with("game-score-ci:"))
        .expect("game-score-ci rule");
    assert!(head.contains("orchestrator-tools"), "{head}");
}

#[test]
fn the_game_score_job_keeps_its_token_out_of_the_checkout_and_the_games() {
    let workflow = read(".github/workflows/ci.yml");
    // A stage job needs the token for the reference only: it reads, and writes no comment.
    let stages = job(&workflow, "game-stage");
    assert!(stages.contains("permissions: { contents: read, actions: read }"));
    assert!(stages.contains("persist-credentials: false"));
    // One step runs the game, with the token in its environment; the harness removes it from the
    // environment of the build and of the games (`launch::TOKENS`).
    let stage = read(".github/actions/game-stage/action.yml");
    assert!(!stages.contains("github.token"), "{stages}");
    assert_eq!(stage.matches("github.token").count(), 1, "{stage}");
    let score = stage.find("make game-score-ci").unwrap();
    assert!(stage[..score].contains("branch=dev&event=push&status=success"));
    assert!(stage[..score].contains("export AOE_BASE_SHA"));
    assert!(stage[..score].contains("GITHUB_REF == refs/heads/dev"));
    let launch = read("crates/harness/src/game_score/pr/launch.rs");
    assert!(launch.contains(r#"["GITHUB_TOKEN", "GH_TOKEN"]"#));
    // The lists and the map come from the nightly game's cache; no list is not a failure.
    assert!(stages.contains("restore-keys: benchmark-stages-"));
    assert!(stage.contains("--package-directory .cache/benchmark/map"));
    let block = job(&workflow, "game-score");
    assert!(block.contains("persist-credentials: false"));
    assert!(!block.contains("pull-requests: write"));
    assert!(block.contains("run: make game-score-join"));
}

#[test]
fn only_a_push_to_dev_leaves_the_reference_and_the_job_uploads_nothing_else() {
    let workflow = read(".github/workflows/ci.yml");
    assert!(!job(&workflow, "game-stage").contains("upload-artifact"));
    let block = read(".github/actions/game-stage/action.yml");
    // The harness names the reference only for the entry a push to dev played itself; the other
    // upload is the stage's outcome, which the join reads.
    assert_eq!(block.matches("upload-artifact").count(), 2);
    assert!(block.contains("if: steps.score.outputs.artifact != ''"));
    assert!(block.contains("name: ${{ steps.score.outputs.artifact }}"));
    let dir = "path: reports/game-stages/game-stage-${{ inputs.stage }}";
    assert!(block.contains(&format!("{dir}/entry.json")));
    assert!(block.contains("name: game-stage-${{ inputs.stage }}"));
    assert!(block.contains(&format!("{dir}/outcome.json")));
    // The map and the lists are never an artifact (docs/geodata/licences.md): only those two files.
    assert_eq!(block.matches("path: reports/").count(), 2, "{block}");
    assert!(!job(&workflow, "game-score").contains("upload-artifact"));
}

#[test]
fn the_game_score_build_never_has_the_token_and_the_run_does() {
    let make = read("make/profiling.mk");
    let goal: Vec<&str> = make
        .lines()
        .skip_while(|line| !line.starts_with("game-score-ci:"))
        .skip(1)
        .take(2)
        .collect();
    assert_eq!(goal.len(), 2, "{goal:?}");
    // A build script of the code under test runs in the first container, the games in the second.
    assert!(goal[0].contains("cargo build --release --locked -p aoe-harness"));
    assert!(!goal[0].contains("GITHUB_TOKEN"), "{}", goal[0]);
    assert!(goal[1].contains("-e GITHUB_TOKEN"));
    assert!(goal[1].contains("target/release/aoe-harness game-score-ci"));
    assert!(!goal[1].contains("cargo "), "{}", goal[1]);
}
