//! The commit hook compiles nothing; only the `checks` leg and `make preflight` run clippy.
use super::super::checks::{Step, steps};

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
    let args = crate::native::CLIPPY;
    assert!(args.contains(&"--all-targets") && args.contains(&"--workspace"));
    assert!(args.contains(&"--locked"));
    let features = args
        .windows(2)
        .find(|pair| pair[0] == "--features")
        .unwrap()[1];
    for bench in ["aoe-simulation/callgrind", "aoe-server/bench-fixtures"] {
        assert!(features.split(',').any(|feature| feature == bench));
    }
    assert_eq!(&args[args.len() - 2..], ["-D", "warnings"]);
}

#[test]
fn static_steps_reject_mutations_before_start_and_after_success_or_failure() {
    use super::super::{Kind, Snapshot, checks::Sequence};
    let repo = super::repo();
    for fails in [false, true] {
        let snapshot = Snapshot::prepare(repo.path(), Kind::Index).unwrap();
        let steps = Sequence::start(&snapshot).unwrap();
        steps.check("clean", |_| Ok(())).unwrap();
        let result = steps.check("mutation", |root| {
            super::put(root, "code.rs", "changed");
            if fails {
                Err("gate failed".into())
            } else {
                Ok(())
            }
        });
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("export altered code.rs")
        );
        assert!(Sequence::start(&snapshot).is_err());
    }
}
