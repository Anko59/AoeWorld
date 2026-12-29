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

/// Exercise the composite's shell step without any Actions runtime or network access.
fn run_cache_step(
    action: &str,
    step: &str,
    vars: &[(&str, &str)],
    files: &[&str],
) -> (bool, String) {
    let source = read(&format!(".github/actions/{action}/action.yml"));
    let step = source.split_once(&format!("    - id: {step}\n")).unwrap().1;
    let script = step.split_once("      run: |\n").unwrap().1;
    let script = script.split("\n    - ").next().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        let path = dir.path().join(".cache/benchmark/stages").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "fixture").unwrap();
    }
    let output = dir.path().join("output");
    let result = std::process::Command::new("bash")
        .current_dir(dir.path())
        .args(["-eo", "pipefail", "-c", script])
        .env("GITHUB_WORKSPACE", dir.path())
        .env("GITHUB_OUTPUT", &output)
        .env("GITHUB_STEP_SUMMARY", dir.path().join("summary"))
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    (
        result.status.success(),
        std::fs::read_to_string(output).unwrap_or_default(),
    )
}

#[test]
fn the_scene_rebuild_uses_the_completed_game_unless_an_exact_attempt_was_requested() {
    let lists = "benchmark-stages-thrace-abc-def-52415748233-1-spread";
    for (pin, key, prefix) in [
        ("", lists, "benchmark-chain-52415748233-1-"),
        ("123-2", lists, "benchmark-chain-123-2-"),
        ("123-2", "", "benchmark-chain-123-2-"),
        ("", "", "benchmark-chain-"),
    ] {
        let vars = [("CHAIN", pin), ("LISTS", key)];
        let actual = run_cache_step("night-scenes", "source", &vars, &[]);
        assert_eq!(actual, (true, format!("prefix={prefix}\n")));
    }
}

#[test]
fn a_cold_draw_plays_again_but_a_broken_hit_or_missing_pin_still_fails() {
    for (pin, key, built, ok) in [
        ("", "", "skipped", true),
        ("123-1", "", "skipped", false),
        ("", "night-scenes-123-1", "skipped", false),
        ("", "", "success", false),
    ] {
        let vars = [("CHAIN", pin), ("MATCH", key), ("BUILT", built)];
        let actual = run_cache_step("night-scenes", "check", &vars, &[]);
        assert_eq!(actual, (ok, String::new()));
    }
    let workflow = read(".github/workflows/nightly.yml");
    let prepare_file = read(".github/workflows/prepare-scenes.yml");
    let prepare = job(&prepare_file, "prepare");
    for name in ["prepare-scenes", "replay-2", "replay-3", "replay-4"] {
        assert!(job(&workflow, name).contains("uses: ./.github/workflows/prepare-scenes.yml"));
        assert!(job(&workflow, "fidelity").contains(&format!("needs.{name}.outputs.draw")));
    }
    let (_, after) = prepare
        .split_once("uses: ./.github/actions/night-scenes")
        .unwrap();
    let replay = after.find("uses: ./.github/actions/night-replay").unwrap();
    assert!(after[..replay].contains("steps.scenes.outputs.ready != 'true'"));
    assert!(after[replay..].contains("run: make benchmark-nightly-summary"));
    assert!(after[replay..].contains("test -s .cache/benchmark/draws/night.json"));
    let (_, upload) = prepare
        .split_once("uses: ./.github/actions/night-seal")
        .unwrap();
    assert!(upload.contains("name: ${{ steps.draw.outputs.name }}"));
    assert!(!prepare.contains("upload-artifact"));
    assert!(upload.contains("key: night-scenes-${{ github.run_id }}-${{ github.run_attempt }}"));
    let measure = job(&workflow, "fidelity");
    assert!(measure.contains("name: ${{ env.DRAW }}"));
    assert!(measure.contains("uses: ./.github/actions/night-open"));
    assert!(measure.contains("sha256sum --check --status"));
    assert!(measure.contains("make fidelity "));
    assert!(measure.contains("!cancelled() && steps.scenes.outputs.ready == 'true'"));
    for action in [
        "night-scenes",
        "night-replay",
        "night-handoff",
        "night-save",
        "night-seal",
        "night-open",
    ] {
        let action = read(&format!(".github/actions/{action}/action.yml"));
        for forbidden in [
            "fail-on-cache-miss",
            "TOKEN",
            "secrets.",
            ": write",
            "github.token",
        ] {
            assert!(!action.contains(forbidden), "{forbidden}");
        }
    }
    let action = read(".github/actions/night-scenes/action.yml");
    assert!(action.contains("run: make benchmark-nightly-summary"));
    assert!(action.contains("stages/checkpoint.json"));
    let replay = read(".github/actions/night-replay/action.yml");
    assert!(replay.contains("make benchmark-tournament"));
    assert!(replay.contains("persist-credentials: false"));
    assert!(!replay.contains("--league-trial"));
}

#[test]
fn an_expired_handoff_restarts_while_a_partial_download_fails() {
    let run = |files: &[&str]| run_cache_step("night-handoff", "check", &[], files);
    let sheet = "league/result.json";
    let save = "league/resume/x.save";
    let moment = "moments/1200-0-0/y.save";
    for absent in [&[][..], &["notes.jsonl"]] {
        assert_eq!(run(absent), (true, String::new()));
    }
    for broken in [
        &[sheet][..],
        &[save],
        &[moment],
        &[sheet, "league/resume/x.json", moment],
    ] {
        assert_eq!(run(broken), (false, String::new()));
    }
    for complete in [[sheet, save], [sheet, moment]] {
        assert_eq!(run(&complete), (true, "found=true\n".to_string()));
    }
}
