//! What a narrowed scope leaves out of the manifest's gate list.
use super::*;

fn gates(paths: &[&str]) -> Selection {
    selection(
        "a".repeat(40),
        Some("b".repeat(40)),
        paths.iter().map(|p| (*p).to_owned()).collect(),
    )
}

fn has(selection: &Selection, gate: &str) -> bool {
    selection.gates.iter().any(|g| g == gate)
}

#[test]
fn benchmarks_and_fuzzing_wait_for_the_dev_push() {
    for path in [
        "crates/sdk-python/src/lib.rs",
        "crates/simulation/src/lib.rs",
    ] {
        let pr = gates(&[path]);
        assert!(pr.jobs["fuzz-smoke"] && has(&pr, "sdk-python-bindings"));
        assert!(!has(&pr, "fuzz-smoke"));
    }
    for path in ["crates/client/src/lib.rs", "crates/simulation/src/lib.rs"] {
        let pr = gates(&[path]);
        for job in ["game-score", "target-performance"] {
            assert!(!pr.jobs[job], "{job}");
        }
        for gate in [
            "perf-pressure",
            "perf-bundle",
            "game-score-ci",
            "fuzz-smoke",
        ] {
            assert!(!has(&pr, gate), "{gate}");
        }
        for gate in ["test-wasm", "browser-check", "test-e2e"] {
            assert!(has(&pr, gate), "{gate}");
        }
    }
}

#[test]
fn dependency_bumps_and_browser_only_changes_list_the_gates_they_run() {
    let bump = gates(&["Cargo.lock"]);
    assert_eq!(bump.static_parts, ["checks"]);
    let listed: BTreeSet<&str> = bump.gates.iter().map(String::as_str).collect();
    assert_eq!(
        listed,
        BTreeSet::from([
            "architecture-check",
            "build-wasm",
            "deny",
            "docs-check",
            "fmt-check",
            "lint",
            "structure-check",
            "workflow-lint"
        ])
    );
    let npm = gates(&["browser/package.json"]);
    assert_eq!(npm.static_parts, ["light"]);
    let web = gates(&["web/index.html", "browser/tests/play.spec.ts"]);
    assert!(has(&web, "test-e2e"));
    for selection in [npm, web] {
        assert!(has(&selection, "browser-check"));
        assert!(!has(&selection, "test-wasm"));
    }
}
