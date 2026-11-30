//! What a narrowed scope leaves out of the manifest's gate list.
use super::*;

fn gates(paths: &[&str]) -> Selection {
    selection(
        "a".repeat(40),
        Some("b".repeat(40)),
        paths.iter().map(|p| (*p).to_owned()).collect(),
    )
}

#[test]
fn the_performance_job_of_a_client_change_lists_the_bundle_size_alone() {
    let client = gates(&["crates/client/src/lib.rs"]);
    for gate in ["perf-instructions", "perf-pressure"] {
        assert!(!client.gates.contains(&gate.to_owned()), "{gate}");
    }
    for gate in ["perf-ci", "perf-wasm-size", "test-wasm", "browser-check"] {
        assert!(client.gates.contains(&gate.to_owned()), "{gate}");
    }
    let simulation = gates(&["crates/simulation/src/lib.rs"]);
    for gate in ["perf-instructions", "perf-pressure", "perf-ci"] {
        assert!(simulation.gates.contains(&gate.to_owned()), "{gate}");
    }
}

#[test]
fn a_bump_lists_the_checks_that_compile_and_the_npm_bump_the_browser_check() {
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
            "structure-check"
        ])
    );
    let npm = gates(&["browser/package.json"]);
    assert_eq!(npm.static_parts, ["light"]);
    assert!(
        npm.gates.contains(&"browser-check".to_owned()),
        "{:?}",
        npm.gates
    );
    assert!(
        !npm.gates.contains(&"test-wasm".to_owned()),
        "{:?}",
        npm.gates
    );
}
