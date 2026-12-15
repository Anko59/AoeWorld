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
fn the_performance_job_of_a_client_change_lists_the_bundle_size_alone() {
    let client = gates(&["crates/client/src/lib.rs"]);
    let size = ["perf-bundle", "perf-wasm-size"];
    let browser = ["test-wasm", "browser-check"];
    assert!(!has(&client, "perf-pressure"));
    for gate in size.into_iter().chain(browser) {
        assert!(has(&client, gate), "{gate}");
    }
    let simulation = gates(&["crates/simulation/src/lib.rs"]);
    for gate in ["perf-pressure", "perf-bundle"] {
        assert!(has(&simulation, gate), "{gate}");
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
