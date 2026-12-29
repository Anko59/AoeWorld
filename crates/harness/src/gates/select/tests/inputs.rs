//! The `game-score` job: it runs when a change can affect the game and says why, and the lists that
//! decide it are the lists its results cache hashes. Real crate graph, real rules.
use super::*;

const JOB: &str = "game-score";

fn runs(items: &[&str]) -> (bool, String) {
    let decision = pull_request(items);
    (decision.jobs[JOB], decision.reasons[JOB].clone())
}

fn inputs() -> JobInputs {
    job_inputs(&rules(), graph(), JOB).expect("the rules name the game score job")
}

#[test]
fn a_change_in_the_build_closure_of_the_server_runs_the_job() {
    for path in [
        "crates/simulation/src/lib.rs",
        "crates/ai/src/lib.rs",
        "crates/map/src/lib.rs",
        "crates/protocol/src/lib.rs",
        "crates/core/src/lib.rs",
        "crates/scenario/src/lib.rs",
        "crates/sdk/src/lib.rs",
        "crates/server/src/lib.rs",
    ] {
        let (runs, reason) = runs(&[path]);
        assert!(runs, "{path}: {reason}");
        assert!(
            reason.starts_with("runs because aoe-server"),
            "{path}: {reason}"
        );
        assert!(reason.contains(path), "{reason}");
    }
}

#[test]
fn the_reason_names_the_crate_the_server_builds_on() {
    assert_eq!(
        runs(&["crates/simulation/src/lib.rs"]).1,
        "runs because aoe-server builds on aoe-simulation, which changed \
         (crates/simulation/src/lib.rs)"
    );
}

#[test]
fn a_change_the_game_cannot_feel_skips_the_job_and_says_why() {
    for path in [
        "crates/client/src/lib.rs",
        "crates/rendering/src/lib.rs",
        "crates/assets/src/lib.rs",
        "crates/geodata/src/lib.rs",
        "docs/new-guide.md",
        "ai/aoe_ai/client.py",
        "browser/tests/smoke.spec.ts",
        "baselines/perf/README.md",
        "crates/harness/src/review/trusted.rs",
        "crates/harness/src/ci_report/format.rs",
    ] {
        let (runs, reason) = runs(&[path]);
        assert!(!runs, "{path}: {reason}");
        assert!(reason.starts_with("skipped because"), "{path}: {reason}");
    }
}

#[test]
fn tests_benchmarks_examples_and_notes_of_a_game_crate_do_not_run_it() {
    for path in [
        "crates/simulation/tests/replay.rs",
        "crates/simulation/benches/tick.rs",
        "crates/ai/examples/demo.rs",
        "crates/simulation/README.md",
    ] {
        assert!(!runs(&[path]).0, "{path}");
    }
    let test = "crates/simulation/tests/replay.rs";
    let source = "crates/simulation/src/lib.rs";
    for paths in [[test, source], [source, test]] {
        let (mixed, reason) = runs(&paths);
        assert!(mixed && reason.contains(source), "{reason}");
    }
    let (mixed, reason) = runs(&["crates/simulation/tests/replay.rs", "crates/ai/src/lib.rs"]);
    assert!(mixed, "one path that counts is enough: {reason}");
}

#[test]
fn the_game_score_itself_and_the_comment_it_writes_run_it_and_the_rest_of_the_harness_does_not() {
    for path in [
        "crates/harness/src/game_score/scenarios/mod.rs",
        "crates/harness/src/game_score/counters/arrival.rs",
        "crates/harness/src/perf_comment/render.rs",
        "crates/harness/src/game_score/tournament/mod.rs",
        "crates/harness/src/game_score/tournament/player.rs",
        "crates/harness/src/game_score/tournament/source.rs",
    ] {
        let (runs, reason) = runs(&[path]);
        assert!(runs, "{path}: {reason}");
        assert_eq!(
            reason,
            format!("runs because {path} is one of its inputs or plumbing")
        );
    }
}

#[test]
fn a_bump_with_a_source_file_runs_it_and_the_workflow_waits_for_the_push() {
    assert!(!runs(&[".github/workflows/ci.yml"]).0);
    assert!(!runs(&["Makefile"]).0);
    for items in [
        &["Cargo.lock", "crates/ai/src/lib.rs"][..],
        &["rust-toolchain.toml", "crates/ai/src/lib.rs"],
    ] {
        assert!(runs(items).0, "{items:?}");
    }
}

#[test]
fn a_dependency_bump_alone_is_a_track_of_its_own_and_runs_no_job() {
    // The lock, the manifests and the toolchain are inputs of the result (they are in its key), but
    // a change to them and to nothing else runs the `checks` leg only (docs/ci-selection.md).
    for path in ["Cargo.lock", "Cargo.toml", "rust-toolchain.toml"] {
        let (runs, reason) = runs(&[path]);
        assert!(!runs, "{path}: {reason}");
    }
}

#[test]
fn a_push_to_dev_runs_it_whatever_changed() {
    let push = decide_for(Cadence::Ci, &[]);
    assert!(push.jobs[JOB]);
    assert!(push.reasons[JOB].starts_with("runs because everything is selected"));
}

#[test]
fn the_job_is_one_of_the_ci_jobs_and_ci_explain_lists_it() {
    let decision = pull_request(&["crates/simulation/src/lib.rs"]);
    let explained = explain::text(
        &decision.jobs,
        &decision.reasons,
        &decision.static_parts,
        &decision.unit,
        &decision.scopes,
    );
    assert!(explained.contains("game-score: runs because aoe-server builds on aoe-simulation"));
}

#[test]
fn the_inputs_are_the_closure_of_the_server_and_the_rules_own_list() {
    let inputs = inputs().paths;
    for expected in [
        "crates/server",
        "crates/simulation",
        "crates/ai",
        "crates/map",
        "crates/protocol",
        "crates/core",
        "crates/scenario",
        "crates/sdk",
        "crates/harness/src/game_score",
        "Cargo.lock",
        "rust-toolchain.toml",
    ] {
        assert!(inputs.iter().any(|input| input == expected), "{expected}");
    }
    for outside in ["crates/client", "crates/rendering", "crates/assets"] {
        assert!(!inputs.iter().any(|input| input == outside), "{outside}");
    }
    let mut sorted = inputs.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted, inputs, "sorted and without duplicates");
}

#[test]
fn the_inputs_carry_the_ignored_files_so_the_key_of_a_result_leaves_them_out() {
    let inputs = inputs();
    for path in [
        "crates/ai/tests/it.rs",
        "crates/simulation/benches/speed.rs",
        "crates/server/examples/demo.rs",
        "crates/ai/README.md",
        "crates/ai/src/notes.md",
    ] {
        assert!(inputs.ignores(path), "{path}");
    }
    for path in [
        "crates/ai/src/lib.rs",
        "crates/ai/Cargo.toml",
        "Cargo.lock",
        "crates/harness/src/game_score/mod.rs",
    ] {
        assert!(!inputs.ignores(path), "{path}");
    }
}

#[test]
fn the_rule_names_workspace_crates_and_tracked_inputs() {
    let rules = rules();
    let rule = &rules.jobs[JOB];
    for name in &rule.crates {
        assert!(graph().is_workspace(name), "{name}");
    }
    for input in &rule.inputs {
        let listed = Command::new("git")
            .current_dir(root())
            .args(["ls-files", "--", input])
            .output()
            .expect("git");
        assert!(
            !String::from_utf8_lossy(&listed.stdout).trim().is_empty(),
            "{input} is not tracked"
        );
    }
}

#[test]
fn only_the_game_score_reads_the_changed_paths_itself() {
    for (name, rule) in &rules().jobs {
        assert_eq!(
            !rule.inputs.is_empty() || !rule.ignore.is_empty(),
            name == JOB,
            "{name}"
        );
    }
}

#[test]
fn rules_reject_a_job_with_a_bad_glob_or_an_unknown_field() {
    let registry = registry();
    let text = std::fs::read_to_string(root().join("gates/ci-rules.json")).expect("rules");
    let parse = |text: &str| Rules::parse(text.as_bytes(), Some(&registry));
    assert!(parse(&text.replace("crates/*/tests/**", "crates/*/tests[1]/**")).is_err());
    assert!(parse(&text.replace("\"ignore\"", "\"ignorez\"")).is_err());
    assert!(parse(&text.replace("\"inputs\"", "\"inputz\"")).is_err());
}
