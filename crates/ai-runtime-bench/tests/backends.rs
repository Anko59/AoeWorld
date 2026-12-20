//! The 20 bots decide identically in both backends, and the WASM sandbox holds.
use aoe_ai_runtime_bench::fixtures::{BOTS, encode, states};
use aoe_ai_runtime_bench::wasm::Runtime;
use aoe_ai_runtime_bench::{NativeBot, guest, report};

fn runtime() -> Runtime {
    Runtime::compile(&guest::build().expect("guest builds")).expect("module compiles")
}

#[test]
fn twenty_bots_decide_identically_in_both_backends() {
    let runtime = runtime();
    let mut wasm: Vec<_> = (0..BOTS).map(|_| runtime.bot().unwrap()).collect();
    let mut native: Vec<_> = (0..BOTS).map(|_| NativeBot).collect();
    let mut distinct = std::collections::BTreeSet::new();
    for state in &states(25, 300) {
        for bot in 0..BOTS {
            let observation = encode(state, bot);
            let expected = native[bot].decide(&observation).unwrap();
            assert_eq!(
                expected,
                wasm[bot].decide(&observation).unwrap(),
                "bot {bot} tick {}",
                state.tick
            );
            assert!(expected.len() > 4, "bot {bot} made no orders");
            if state.tick == 0 {
                distinct.insert(expected);
            }
        }
    }
    assert!(
        distinct.len() > 1,
        "the bots must not all decide the same thing"
    );
}

#[test]
fn a_misbehaving_guest_is_stopped_and_cannot_reach_the_host() {
    let runtime = runtime();
    assert!(
        runtime.imports().is_empty(),
        "the guest asks for host functions: {:?}",
        runtime.imports()
    );
    let found = report::isolation(&runtime).unwrap();
    assert!(
        found["infinite_loop"].as_str().unwrap().contains("fuel"),
        "{found}"
    );
    assert_ne!(found["memory_hoard_4096_mib"], "NOT STOPPED", "{found}");
    assert!(
        found["memory_after_hoard_bytes"].as_u64().unwrap() <= 16 << 20,
        "{found}"
    );
    assert_eq!(found["fresh_bot_still_decides"], true);
}
