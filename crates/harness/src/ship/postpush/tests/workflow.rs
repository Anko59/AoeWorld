use std::path::Path;

fn read(path: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
    .unwrap()
}

#[test]
fn the_make_targets_and_the_hook_route_reach_the_subcommands() {
    let make = read("make/ship.mk");
    assert!(make.contains("carry-review:\n\t@.agents/hooks/harness.sh exec carry-review"));
    assert!(!make.contains("update-prs"));
    let route = read(".agents/hooks/harness.sh");
    assert!(route.contains("carry-review) probe=crates/harness/src/ship/postpush/carry.rs"));
    assert!(!route.contains("update-prs"));
}
