//! The commit hook compiles nothing; only the `checks` leg and `make preflight` run clippy.
use super::super::checks::{Step, clippy_args, steps};

#[test]
fn the_commit_hook_steps_compile_nothing() {
    assert_eq!(
        steps(false),
        [Step::Fmt, Step::Structure, Step::Architecture, Step::Docs]
    );
}

#[test]
fn the_compiling_steps_add_clippy_over_every_target_and_the_wasm_check() {
    let all = steps(true);
    assert_eq!(&all[..4], steps(false).as_slice());
    assert_eq!(&all[4..], [Step::Clippy, Step::WasmCheck]);
    let args = clippy_args();
    assert!(args.contains(&"--all-targets") && args.contains(&"--workspace"));
    assert!(args.contains(&"--locked"));
    assert_eq!(&args[args.len() - 2..], ["-D", "warnings"]);
}
