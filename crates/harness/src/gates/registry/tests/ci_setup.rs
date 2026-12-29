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
    let makefile = read("Makefile");
    let head = makefile
        .lines()
        .find(|line| line.starts_with("perf-comment:"))
        .expect("perf-comment rule");
    assert!(head.contains("orchestrator-tools"), "{head}");
}

#[test]
fn the_performance_comment_is_the_last_step_of_the_performance_job() {
    let workflow = read(".github/workflows/ci.yml");
    assert!(!workflow.contains("\n  perf-comment:\n"));
    let block = job(&workflow, "target-performance");
    let comment = block
        .lines()
        .find(|line| line.contains("run: make perf-comment"))
        .expect("the comment step");
    // Informational: a failed comment never fails the job.
    assert!(comment.contains("continue-on-error: true"), "{comment}");
    assert!(comment.contains("github.event_name == 'pull_request'"));
    assert!(comment.contains("!cancelled()"));
    // The job's own status reaches the comment, which cannot read a conclusion the job lacks yet.
    assert!(comment.contains("AOE_JOB_STATUS: \"${{ job.status }}\""));
    assert!(block.contains("pull-requests: write"));
    // The token that may write to the pull request is not left in the checkout.
    assert!(block.contains("persist-credentials: false"));
    let upload = block.find("name: performance-report").unwrap();
    assert!(upload < block.find("run: make perf-comment").unwrap());
    // Nothing but the cache save of the job (if it has one) follows: it prunes the build output
    // the comment's harness run needs.
    let after = block.split_once("run: make perf-comment").unwrap().1;
    let steps: Vec<_> = after
        .lines()
        .filter(|line| line.starts_with("      - ") && !line.contains("env:"))
        .collect();
    assert!(
        steps.iter().all(|line| line.contains("rust-cache-save")),
        "{steps:?}"
    );
}

#[test]
fn the_workflow_stays_within_the_budget_the_game_score_job_left_it() {
    // 480 lines on dev, 13 for the job, and 4 that a pull request of another worker adds: 497.
    let lines = read(".github/workflows/ci.yml").lines().count();
    assert!(lines <= 497, "ci.yml has {lines} lines");
}

#[test]
fn the_game_score_job_is_selected_like_the_others_and_the_required_check_waits_for_it() {
    let workflow = read(".github/workflows/ci.yml");
    // The stage jobs run when the rule selects them; the join runs after them, whatever they ended.
    let stages = job(&workflow, "game-stage");
    assert!(stages.contains("if: ${{ needs.select.outputs.game_score == 'true' }}"));
    assert!(workflow.contains("game_stages: ${{ steps.manifest.outputs.game_stages }}"));
    assert!(workflow.contains(
        "AOE_GAME_PHASES: ${{ contains(github.event.pull_request.body, 'game-score-count:') }}"
    ));
    assert!(read("Makefile").contains("-e AOE_GAME_PHASES"));
    assert!(stages.contains("fail-fast: false"));
    assert!(stages.contains("fromJSON(needs.select.outputs.game_stages)"));
    assert!(stages.contains("timeout-minutes: ${{ matrix.minutes }}"));
    assert!(stages.contains(r#"timeout-minutes: "${{ matrix.first }}", uses: ./.github/actions/game-stage, with: { stage: '${{ matrix.stage }}' }"#));
    for (field, budget) in [("then", r#""${{ matrix.second }}""#), ("last", "180")] {
        assert!(stages.contains(&format!(
            r#"if: "!cancelled() && matrix.{field} != ''", timeout-minutes: {budget}, uses: ./.github/actions/game-stage, with: {{ stage: '${{{{ matrix.{field} }}}}' }}"#
        )));
    }
    let block = job(&workflow, "game-score");
    assert!(block.contains("needs: [select, game-stage]"));
    assert!(block.contains("if: ${{ !cancelled() && needs.select.outputs.game_score == 'true' }}"));
    assert!(workflow.contains("game_score: ${{ steps.manifest.outputs.game_score }}"));
    let required = job(&workflow, "required");
    assert!(required.contains("game-score, qualification, exhaustive]"));
    assert!(required.contains(r#""game-score":"${{ needs['game-score'].result }}""#));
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
    // The join writes the comment: the token is in that one step, not in the checkout.
    let block = job(&workflow, "game-score");
    assert!(block.contains("permissions: { contents: read, actions: read, pull-requests: write }"));
    assert!(block.contains("persist-credentials: false"));
    assert_eq!(block.matches("github.token").count(), 1, "{block}");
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

#[test]
fn required_always_runs_and_fails_at_once_after_a_failed_or_cancelled_job() {
    let workflow = read(".github/workflows/ci.yml");
    let required = job(&workflow, "required");
    // GitHub counts a skipped required check as passed, so no condition may skip this job.
    assert!(required.contains("\n    if: always()"));
    // The early end can only fail, and `ci-check` refuses both results as well (gates/tests.rs).
    let early = required
        .find(r#"(contains(needs.*.result, 'failure') || contains(needs.*.result, 'cancelled'))", run: "echo '::error::a needed job failed or was cancelled'; exit 1" }"#)
        .expect("early end");
    assert!(early < required.find("actions/checkout@").unwrap());
    assert!(required.contains("run: make ci-check"));
}

#[test]
fn the_three_stages_share_one_build_only_on_ordinary_pull_requests() {
    use crate::gates::game_stages;
    use serde_json::json;
    assert_eq!(
        game_stages("pull_request", false),
        json!({"include": [
            {"stage":"early","then":"middle","last":"late","minutes":330,"first":60,"second":90}
        ]})
    );
    for event in ["push", "workflow_dispatch"] {
        assert_eq!(
            game_stages(event, false),
            json!({"include": [
                {"stage":"early","then":"middle","minutes":150,"first":150,"second":150},
                {"stage":"late","minutes":180,"first":180}
            ]})
        );
    }
    for (event, phases) in [("schedule", false), ("pull_request", true)] {
        assert_eq!(
            game_stages(event, phases),
            json!({"include": [
                {"stage":"early","then":"middle","minutes":240,"first":240,"second":240},
                {"stage":"late","minutes":300,"first":300}
            ]})
        );
    }
}
