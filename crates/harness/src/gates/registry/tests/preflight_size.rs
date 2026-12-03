use super::*;

#[test]
fn preflight_leaves_the_wasm_build_and_size_cap_to_ci() {
    let registry = registry();
    let plan = |changed: &str| {
        let impact = registry.classify(&paths(&[changed]));
        registry.plan(Cadence::Preflight, &impact.suites).unwrap()
    };
    // The cap compares with the same baseline as perf-bundle, which CI runs on the pull request
    // (docs/performance.md); `make perf-wasm-cap` stays for an agent who changed the client.
    for changed in ["crates/client/src/lib.rs", "docs/testing.md"] {
        let plan = plan(changed);
        for gate in ["build-wasm", "perf-wasm-size", "perf-wasm-cap"] {
            assert!(!plan.gates.contains(&gate.into()), "{changed}: {gate}");
        }
    }
    let impact = registry.classify(&paths(&["crates/client/src/lib.rs"]));
    let pr = registry.plan(Cadence::Pr, &impact.suites).unwrap();
    let (wasm, size) = (
        pr.gates.iter().position(|g| g == "build-wasm"),
        pr.gates.iter().position(|g| g == "perf-wasm-size"),
    );
    assert!(wasm.is_some() && wasm < size, "{:?}", pr.gates);
}
