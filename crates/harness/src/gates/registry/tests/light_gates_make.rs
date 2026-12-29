//! The light gates run the judge origin/dev built, so a change to a game crate rebuilds nothing
//! before format, structure, architecture and documentation are checked; CI and
//! `AOE_BRANCH_GATES` run the checkout's own build (docs/local-gates.md).
use std::{fs, path::Path};

fn text(file: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(file),
    )
    .unwrap()
}

/// The recipe lines of `goal` (one or more goals before the colon), up to the next blank line.
fn recipe(file: &str, goal: &str) -> String {
    let text = text(file);
    let start = text
        .lines()
        .position(|line| {
            line.split_once(':')
                .is_some_and(|(names, _)| names.split_whitespace().any(|name| name == goal))
        })
        .unwrap_or_else(|| panic!("{goal} not in {file}"));
    text.lines()
        .skip(start + 1)
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_light_gates_run_through_the_pinned_judge_and_not_cargo_run() {
    for goal in [
        "fmt",
        "fmt-check",
        "structure-check",
        "architecture-check",
        "docs-check",
        "hooks-install",
        "hooks-check",
        "pre-commit",
    ] {
        assert_eq!(
            recipe("Makefile", goal).trim(),
            "@$(LIGHT_GATE) $@",
            "{goal}"
        );
    }
    let light = recipe("Makefile", "preflight-light");
    assert!(light.contains("$(LIGHT_GATE) preflight --part light"));
    assert!(!light.contains("cargo run"));
    let fixtures = recipe("make/geodata.mk", "check-fixtures-report");
    assert!(fixtures.contains("$(LIGHT_FIND) "), "{fixtures}");
    assert!(
        fixtures.contains("$(LIGHT_PROGRAM) check-fixtures"),
        "{fixtures}"
    );
    assert!(!fixtures.contains("cargo run"), "{fixtures}");
}

#[test]
fn ci_and_a_branch_that_changes_a_gate_run_the_checkouts_own_build() {
    let makefile = text("Makefile");
    let own = "LIGHT_PROGRAM = $(JOB_PROGRAM)";
    assert!(makefile.contains("JOB_PROGRAM = $(if $(filter true,$(GITHUB_ACTIONS)),target/debug/aoe-harness,cargo run --locked -p aoe-harness --)"));
    assert!(
        makefile
            .contains("deny: policy-tools $(if $(filter true,$(GITHUB_ACTIONS)),job-bootstrap)")
    );
    assert!(makefile.contains("$(JOB_PROGRAM) deny"));
    let pinned = "LIGHT_PROGRAM = $$p";
    assert!(makefile.contains("ifneq ($(or $(CI),$(AOE_BRANCH_GATES)),)"));
    assert!(makefile.contains("LIGHT_FIND = p=$$(.agents/hooks/harness.sh program) || exit 1;"));
    let own_at = makefile.find(own).expect("the checkout's own build");
    let pinned_at = makefile.find(pinned).expect("the pinned judge");
    assert!(own_at < pinned_at, "CI's branch comes first");
    assert!(makefile[own_at..pinned_at].contains("LIGHT_PREREQ = disk-precheck"));
    // Nothing of the checkout is built to find the judge: the pinned goals need no job binary.
    assert!(makefile[pinned_at..].contains("LIGHT_PREREQ = resource-bootstrap"));
    assert!(makefile.contains("LIGHT_GATE = $(LIGHT_FIND) $(DOCKER_RUN) $(LIGHT_PROGRAM)"));
}

#[test]
fn the_launcher_documents_its_program_event() {
    assert!(text(".agents/hooks/harness.sh").contains("#   harness.sh program"));
}
