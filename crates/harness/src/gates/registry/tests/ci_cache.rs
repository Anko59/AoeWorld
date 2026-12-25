//! The Rust build caches of the CI jobs and the budget that keeps them under the repository's 10 GB.
use super::{ci_setup::read, job_mapping::workflow_job as job};
use std::path::Path;

/// The steps of a job, one string each (a step starts with `      - `).
fn steps(block: &str) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for line in block
        .lines()
        .skip_while(|line| line.trim() != "steps:")
        .skip(1)
    {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with("      - ") {
            steps.push(String::new());
        }
        if let Some(step) = steps.last_mut() {
            step.push_str(line);
            step.push('\n');
        }
    }
    steps
}

#[test]
fn every_compiling_job_restores_a_leg_and_the_green_job_saves_it_last() {
    let workflow = read(".github/workflows/ci.yml");
    for (name, leg) in [
        ("browser", "browser"),
        ("e2e", "e2e"),
        ("target-performance", "perf"),
    ] {
        let block = job(&workflow, name);
        let restore = format!("rust-cache-restore, with: {{ leg: {leg} }}");
        let save = format!("rust-cache-save, with: {{ leg: {leg} }}");
        assert!(block.contains(&restore), "{name} restores leg {leg}");
        assert!(block.contains(&save), "{name} saves leg {leg}");
        // The save prunes the workspace artifacts: only artifact uploads may follow it.
        let all = steps(block);
        let at = all
            .iter()
            .position(|step| step.contains("rust-cache-save"))
            .unwrap();
        for step in &all[at + 1..] {
            assert!(
                step.contains("upload-artifact"),
                "{name}: after the save: {step}"
            );
        }
    }
    // The four shards build the same thing: one of them saves.
    let e2e = job(&workflow, "e2e");
    let save_line = e2e.lines().find(|l| l.contains("rust-cache-save")).unwrap();
    assert!(save_line.contains("matrix.shard == 1"), "{save_line}");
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
    let build = goal
        .find("$(if $(filter true,$(RUST_CACHE_EXACT)),,$(DOCKER_RUN) cargo build --release")
        .expect("release dependencies");
    let run = goal
        .find("cargo run --locked -p aoe-harness -- perf-bundle")
        .expect("debug comparison");
    assert!(build < run);
}

#[test]
fn debug_harness_jobs_read_the_checks_cache_without_saving_it() {
    let workflow = read(".github/workflows/ci.yml");
    for name in ["select", "required", "game-score", "fuzz-smoke"] {
        let block = job(&workflow, name);
        let restore = block
            .find("rust-cache-restore, with: { leg: checks }")
            .expect(name);
        assert!(restore < block.find("run: make ").expect(name), "{name}");
        assert!(!block.contains("rust-cache-save"), "{name}");
    }
    assert!(job(&workflow, "static").contains("matrix.part == 'light' && 'checks' || matrix.part"));
}

#[test]
fn the_run_shares_the_harness_build_of_select_only_for_the_same_tree() {
    let workflow = read(".github/workflows/ci.yml");
    let select = job(&workflow, "select");
    let share = select.find("actions/harness-share").expect("select shares");
    assert!(select.find("run: make ci-select").unwrap() < share);
    assert_eq!(workflow.matches("actions/harness-share").count(), 1);

    let restore = read(".github/actions/rust-cache-restore/action.yml");
    // `required` checks the selection with a harness it compiled itself.
    assert!(restore.contains(r#"["select","required","game-stage"]"#));
    // Sources get an old date only once the build is known to be of this very tree, and no
    // workspace artifact of another tree is left beside them.
    let prune = restore.find("-name 'aoe_*'").expect("prune");
    let unpack = restore.find("tar --extract").expect("unpack");
    let tree = restore
        .find(r#""$(git rev-parse 'HEAD^{tree}')" ]"#)
        .expect("tree check");
    let date = restore.find("touch --no-dereference").expect("dates");
    assert!(prune < unpack && unpack < tree && tree < date);
    let share = read(".github/actions/harness-share/action.yml");
    assert!(share.contains("git rev-parse 'HEAD^{tree}' > target/debug/aoe-harness-tree"));
    assert!(share.contains("retention-days: 1"));
    // Its record differs from one cache leg to another: without it the harness compiles again.
    for part in [
        ".fingerprint/blake3-*",
        "build/blake3-*",
        "deps/libblake3-*",
    ] {
        assert!(share.contains(&format!("target/debug/{part}")), "{part}");
    }
    // Older than the leg's own copies of its dependencies, it would be stale there.
    let dated = share.find("--reference=\"$oldest\"").expect("dated");
    assert!(dated < share.find("tar --null").unwrap());
    // One artifact per run, replaced when the run starts again: two archives never land on one file.
    assert!(share.contains("name: harness-build\n") && share.contains("overwrite: true"));
    assert!(restore.contains("name: harness-build,") && !restore.contains("merge-multiple"));
    // An archive that does not unpack makes the job compile the harness, not fail.
    assert!(restore.contains("if ! zstd -dcq"));
}

#[test]
fn the_browser_shards_play_one_client_and_server_built_once() {
    let workflow = read(".github/workflows/ci.yml");
    let build = job(&workflow, "e2e-build");
    let shards = job(&workflow, "e2e");
    // The same leg in both: the crates are only up to date beside the libraries they were built on.
    let leg = "rust-cache-restore, with: { leg: e2e }";
    let place = |block: &str, part: &str| block.find(part).unwrap_or_else(|| panic!("{part}"));
    assert!(place(build, leg) < place(build, "run: make e2e-build"));
    assert!(place(build, "run: make e2e-build") < place(build, "with: { part: pack }"));
    assert!(build.contains("needs.select.outputs.e2e == 'true'"));
    assert!(shards.contains("needs: [select, e2e-build]"));
    assert!(place(shards, leg) < place(shards, "with: { part: unpack }"));
    assert!(place(shards, "with: { part: unpack }") < place(shards, "run: make test-e2e"));

    // The build job and the suite compile with the same recipes.
    let make = read("make/jobs.mk");
    let recipe = |goal: &str| {
        let text = make.split_once(&format!("\n{goal}: ")).expect("goal").1;
        text.split_once("\n\n").expect("end").0.to_owned()
    };
    assert!(recipe("e2e-build-steps").contains("build-wasm-steps"));
    for goal in ["e2e-build-steps", "test-e2e-steps"] {
        assert!(recipe(goal).contains("@$(E2E_SERVER_BUILD)"), "{goal}");
    }

    let share = read(".github/actions/browser-share/action.yml");
    // Whole seconds would make a crate look older than a library built in the same second.
    assert!(share.contains("tar --format=posix"));
    let unpack = place(&share, "tar --extract");
    let tree = place(&share, r#""$(git rev-parse 'HEAD^{tree}')" ]"#);
    assert!(place(&share, "prune || {") < unpack && unpack < tree);
    assert!(tree < place(&share, "touch --no-dereference"));
    assert!(share.contains("overwrite: true") && share.contains("retention-days: 1"));
    // An archive that does not unpack makes the shard compile, not fail.
    assert!(share.contains("if ! zstd -dcq"));
}

#[test]
fn the_save_keeps_dependencies_only() {
    let save = read(".github/actions/rust-cache-save/action.yml");
    let prune = save
        .find("-name 'aoe_*'")
        .expect("workspace artifacts are removed");
    assert!(prune < save.find("actions/cache/save@").unwrap());
    assert!(save.contains("-name 'libaoe_*'") && save.contains("-name 'aoe-*'"));
    assert!(save.contains("-path '*/deps/*' -type f -perm -u+x ! -name '*.*' -delete"));
    assert!(save.contains("github.event_name == 'push' && github.ref == 'refs/heads/dev'"));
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
