//! The Rust build caches of the CI jobs and the budget that keeps them under the repository's 10 GB.
use super::{ci_setup::read, job_mapping::workflow_job as job};
use std::path::Path;

#[test]
fn every_compiling_job_restores_a_leg_and_the_green_job_saves_it_last() {
    let workflow = read(".github/workflows/ci.yml");
    for (name, leg) in [
        ("browser", "browser"),
        ("e2e", "e2e-dev"),
        ("target-performance", "perf"),
    ] {
        let block = job(&workflow, name);
        let restore = format!("rust-cache-restore, with: {{ leg: {leg} }}");
        let save = format!("rust-cache-save, with: {{ leg: {leg} }}");
        assert!(block.contains(&restore), "{name} restores leg {leg}");
        assert!(block.contains(&save), "{name} saves leg {leg}");
        // Save mutates target. Only report uploads may follow it.
        let (_, after) = block.split_once(&save).unwrap();
        for step in after.split("\n      - ").skip(1) {
            assert!(
                step.contains("upload-artifact"),
                "{name}: after save: {step}"
            );
        }
    }
    assert_eq!(job(&workflow, "e2e").matches("rust-cache-save").count(), 1);
}

#[test]
fn the_game_score_job_reads_the_release_dependencies_of_the_performance_leg_and_saves_nothing() {
    // It builds the harness in release, as `perf-bundle` does: the leg `perf` holds exactly those
    // dependencies, so a leg of its own would be a sixth cache of the same files.
    let workflow = read(".github/workflows/ci.yml");
    let block = job(&workflow, "game-stage");
    assert!(
        block.contains("rust-cache-restore, with: { leg: perf }"),
        "{block}"
    );
    assert!(!block.contains("rust-cache-save"), "{block}");
    let performance = job(&workflow, "target-performance");
    assert!(performance.contains("rust-cache-save, with: { leg: perf }"));
    assert!(performance.contains("run: make perf-bundle"));
    // The size comparison itself runs in the debug harness; a leg that will be saved anew gets the
    // release dependencies first.
    let make = read("make/jobs.mk");
    let goal = make.split_once("\nperf-bundle:").expect("goal").1;
    let goal = goal.split_once("\n\n").unwrap().0;
    let writer = goal
        .find("$(if $(filter push:refs/heads/dev,$(GITHUB_EVENT_NAME):$(GITHUB_REF)),")
        .expect("only dev publishes the perf cache");
    let build = goal
        .find("$(if $(filter true,$(RUST_CACHE_EXACT)),,$(DOCKER_RUN) cargo build --release")
        .expect("release dependencies");
    let run = goal
        .find("$(JOB_PROGRAM) perf-bundle")
        .expect("debug comparison");
    assert!(writer < build && build < run);
    assert_eq!(goal.matches("cargo build --release").count(), 1);
}

#[test]
fn each_consumer_uses_its_own_cargo_records() {
    let workflow = read(".github/workflows/ci.yml");
    for name in ["game-score", "fuzz-smoke"] {
        let block = job(&workflow, name);
        let restore = block
            .find("rust-cache-restore, with: { leg: checks }")
            .expect(name);
        assert!(restore < block.find("run: make ").expect(name), "{name}");
        assert!(!block.contains("rust-cache-save"), "{name}");
    }
    let checks = job(&workflow, "static");
    assert_eq!(checks.matches("leg: \"${{ env.LEG }}\"").count(), 2);
    assert!(checks.contains("'wasm' && 'perf'"));
    assert!(checks.contains("format('unit{0}', matrix.group || 'harness') || 'checks'"));
    assert!(checks.contains("matrix.part == 'lint' || matrix.part == 'unit'"));
}

#[test]
fn the_run_shares_only_the_executable_from_the_same_tree() {
    let workflow = read(".github/workflows/ci.yml");
    let warm = job(&workflow, "warm");
    let share = warm.find("actions/harness-share").unwrap();
    assert!(warm.find("run: make job-bootstrap").unwrap() < share);
    assert_eq!(warm.matches("leg: warm").count(), 2);
    assert_eq!(workflow.matches("actions/harness-share").count(), 1);
    let share = read(".github/actions/harness-share/action.yml");
    assert!(share.contains("git rev-parse 'HEAD^{tree}' > target/debug/aoe-harness-tree"));
    assert!(share.contains("retention-days: 1"));
    assert!(share.contains("name: harness-build\n") && share.contains("overwrite: true"));
    assert!(share.contains("target/debug/aoe-harness\n") && !share.contains("deps/"));
    let restore = read(".github/actions/rust-cache-restore/action.yml");
    assert!(restore.contains("github.job != 'warm' && github.job != 'game-stage'"));
    assert!(restore.contains("name: harness-build,") && !restore.contains("merge-multiple"));
    let check = restore.find("git rev-parse 'HEAD^{tree}'").unwrap();
    assert!(restore.find("rm -f target/debug/aoe-harness").unwrap() < check);
    assert!(check < restore.find("install -D").unwrap());
    assert!(!restore.contains("continue-on-error"));
}

#[test]
fn only_prs_backdate_identical_files_and_only_dev_writes_caches() {
    let save = read(".github/actions/rust-cache-save/action.yml");
    let restore = read(".github/actions/rust-cache-restore/action.yml");
    let key = "key: rust-shared-${{ inputs.leg }}-v2-${{ github.sha }}";
    assert!(save.contains(key) && restore.contains(key));
    assert!(restore.contains("restore-keys: |\n          rust-shared-${{ inputs.leg }}-\n"));
    let guard = restore.find("$GITHUB_EVENT_NAME == pull_request").unwrap();
    let matches = restore.find("comm -z -12 target/dev-index").unwrap();
    assert!(guard < matches && matches < restore.find("touch --no-dereference").unwrap());
    assert!(restore.contains("-name 'libaoe_*'") && restore.contains("-name 'aoe-*'"));
    assert!(restore.contains("-path '*/deps/*' -type f -perm -u+x ! -name '*.*' -delete"));
    assert!(save.contains("git ls-files -sz | LC_ALL=C sort -z > target/dev-index"));
    assert!(save.contains("github.event_name == 'push' && github.ref == 'refs/heads/dev'"));
    assert!(save.contains("if: steps.trim.outcome == 'success'"));
}

#[test]
fn only_a_workflow_without_pull_request_code_may_delete_caches() {
    // `actions: write` lets a token delete caches: the validation workflow, which runs the code of
    // pull requests, never has it; the one workflow that has it runs dev's code only.
    let workflows = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    for entry in std::fs::read_dir(workflows).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(entry.path()).unwrap();
        let allowed = name == "cache-trim.yml";
        assert_eq!(text.contains("actions: write"), allowed, "{name}");
    }
    let trim = read(".github/workflows/cache-trim.yml");
    assert!(trim.contains("workflow_run:") && trim.contains("branches: [dev]"));
    assert!(!trim.contains("pull_request"));
    assert!(trim.contains("ref: dev"));
    let action = read(".github/actions/cache-trim/action.yml");
    assert!(action.contains("--ref refs/heads/dev --key rust-shared-"));
    assert!(action.contains("gh cache delete"));
    // The game map package and the Docker layers are not Rust legs and are never listed.
    assert!(!action.contains("buildkit") && !action.contains("--key game-map"));
}
