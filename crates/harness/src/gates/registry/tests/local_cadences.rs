//! The cadences an agent's machine runs by itself (edit, stop, commit, preflight) hold only
//! what compiles nothing; CI's `pr`/`ci` cadences keep every gate (docs/shipping.md).
use super::*;

const LOCAL: [Cadence; 4] = [
    Cadence::Edit,
    Cadence::Stop,
    Cadence::Commit,
    Cadence::Preflight,
];

fn local_gates(registry: &Registry) -> BTreeSet<&str> {
    registry
        .gates
        .iter()
        .filter(|gate| gate.cadences.iter().any(|c| LOCAL.contains(c)))
        .map(|gate| gate.id.as_str())
        .collect()
}

#[test]
fn only_checks_that_compile_nothing_run_on_the_local_cadences() {
    let registry = registry();
    // Format, structure, architecture, documentation (`make preflight-light`); the fixture
    // report, which only the local machine can run (it reads packages CI does not have); and the
    // browser's TypeScript and lint checks, which compile no Rust and take 14 s in 276 MB; and
    // actionlint over the workflows (#1257).
    assert_eq!(
        local_gates(&registry),
        BTreeSet::from([
            "architecture-check",
            "browser-check",
            "check-fixtures-report",
            "docs-check",
            "fmt-check",
            "structure-check",
            "workflow-lint",
        ])
    );
}

#[test]
fn every_gate_that_compiles_or_tests_keeps_its_ci_cadence() {
    let registry = registry();
    for id in [
        "lint",
        "deny",
        "build-wasm",
        "test-unit",
        "perf-smoke",
        "perf-wasm-size",
    ] {
        let gate = registry.gates.iter().find(|g| g.id == id).unwrap();
        assert!(
            gate.cadences.contains(&Cadence::Pr),
            "{id} left the pr cadence"
        );
        assert!(
            gate.cadences.contains(&Cadence::Ci),
            "{id} left the ci cadence"
        );
        assert!(
            !gate.cadences.iter().any(|c| LOCAL.contains(c)),
            "{id} runs locally"
        );
    }
}

#[test]
fn a_rust_change_plans_no_compiler_gate_for_the_stop_hook_or_make_ship() {
    let registry = registry();
    let impact = registry.classify(&paths(&["crates/simulation/src/lib.rs"]));
    for cadence in [Cadence::Stop, Cadence::Preflight, Cadence::Commit] {
        let plan = registry.plan(cadence, &impact.suites).unwrap();
        for gate in ["lint", "deny", "build-wasm", "perf-wasm-cap", "test-unit"] {
            assert!(
                !plan.gates.contains(&gate.into()),
                "{cadence:?} plans {gate}"
            );
        }
    }
    let ship = registry.plan(Cadence::Preflight, &impact.suites).unwrap();
    assert!(ship.gates.contains(&"fmt-check".into()));
    assert!(ship.gates.contains(&"architecture-check".into()));
}

#[test]
fn the_wasm_size_cap_stays_a_gate_agents_run_by_hand() {
    let registry = registry();
    let cap = registry
        .gates
        .iter()
        .find(|g| g.id == "perf-wasm-cap")
        .unwrap();
    assert!(cap.cadences.is_empty() && cap.blocks.is_empty());
    assert_eq!(cap.command, "make perf-wasm-cap");
}
