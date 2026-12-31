use super::*;
use crate::gates::pins::workflow_job as try_workflow_job;

/// The text of one top-level job of the workflow, up to the next job.
pub(super) fn workflow_job<'a>(workflow: &'a str, job: &str) -> &'a str {
    try_workflow_job(workflow, job).unwrap_or_else(|| panic!("workflow job {job}"))
}

#[test]
fn the_job_map_includes_both_browser_gates() {
    let registry = registry();
    assert_eq!(registry.jobs["web"], paths(&["browser-check"]));
    assert_eq!(registry.jobs["browser"], paths(&["test-wasm"]));
    let names = "static native-coverage web browser e2e target-performance fuzz-smoke game-score qualification exhaustive";
    let expected = names
        .split_whitespace()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        registry.jobs.keys().cloned().collect::<BTreeSet<_>>(),
        expected
    );
}

#[test]
fn transitive_only_job_membership_cannot_hide_a_selected_gate() {
    let mut value = proposal();
    value["jobs"]["target-performance"] = json!(["perf-bundle", "perf-pressure"]);
    // perf-bundle still depends on perf-wasm-size, but direct selection must
    // nevertheless identify the job that executes the selected prerequisite.
    assert!(
        parse(&value)
            .unwrap_err()
            .to_string()
            .contains("no job coverage")
    );
}

#[test]
fn independent_prerequisite_selects_its_executing_job_without_broadening_suites() {
    let mut value = proposal();
    gate_mut(&mut value, "perf-wasm-size")["suites"] = json!(["static"]);
    let registry = parse(&value).expect("valid covered gate");
    let impact = registry.classify(&paths(&["docs/testing.md"]));
    let plan = registry.plan(Cadence::Ci, &impact.suites).expect("CI plan");
    assert_eq!(plan.suites, suite_set(&["docs", "static"]));
    assert!(plan.gates.contains(&"perf-wasm-size".into()));
    assert!(plan.jobs["target-performance"]);
    assert!(!plan.jobs["native-coverage"]);
}

fn workflow() -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml"),
    )
    .expect("CI workflow")
}

#[test]
fn league_changes_run_pytest_once_in_the_required_lint_job() {
    let workflow = workflow();
    let filter = workflow_job(&workflow, "filter");
    let (specific, _) = filter.split_once("|ai/*) server=true").unwrap();
    assert!(specific.contains("ai/league/*|ai/tests/*) server=true league=true ;;"));
    assert!(filter.contains("league: ${{ steps.paths.outputs.league }}"));
    assert!(filter.contains("daily league; do"));
    assert!(filter.contains(r#"if $wasm || $server || $harness; then static='["lint","unit"]'"#));
    let checks = workflow_job(&workflow, "static");
    assert_eq!(checks.matches("run: make test-league").count(), 1);
    assert!(checks.contains(
        "if: matrix.part == 'lint' && needs.filter.outputs.league == 'true'\n        run: make test-league"
    ));
    assert!(workflow_job(&workflow, "exhaustive").contains("run: make test-league"));
}

#[test]
fn the_aggregate_sees_every_job_and_the_filter_is_not_optional() {
    let workflow = workflow();
    let required = workflow_job(&workflow, "required");
    let needs = required
        .split_once("needs: [")
        .unwrap()
        .1
        .split_once(']')
        .unwrap()
        .0;
    for job in registry()
        .jobs
        .keys()
        .map(String::as_str)
        .chain(["filter", "warm", "game-stage"])
    {
        assert!(needs.split(", ").any(|name| job == name), "{job}");
        assert!(
            required.contains(&format!(".{job}")) || required.contains(&format!(r#".["{job}"]"#)),
            "{job}"
        );
        workflow_job(&workflow, job);
    }
    let make = super::ci_setup::read("Makefile");
    assert!(make.contains("preflight-wasm: build-wasm"));
    assert!(make.contains("preflight-lint: disk-precheck"));
    assert!(workflow.contains(r#"groups='["harness","simulation","sdk","rest"]'"#));
    assert!(workflow.contains(r#"if $wasm; then static='["lint","unit","wasm"]'"#));
    assert!(
        workflow_job(&workflow, "release-candidate")
            .contains("!cancelled() && needs.required.result == 'success'")
    );
    assert!(workflow.contains("browser/*) web=true client=true"));
    assert!(required.contains("if: always()"));
    assert!(required.contains(".filter.result == \"success\""));
    assert!(required.contains(r#"$p[$key] == "false" and . == "skipped""#));
    assert!(required.contains(r#"$p[$key] == "true" and . == "success""#));
    for job in ["filter", "required"] {
        let block = workflow_job(&workflow, job);
        assert!(!block.contains("make ") && !block.contains("docker-setup"));
    }
}

#[test]
fn the_qualification_job_runs_after_merge_and_never_on_pull_requests() {
    let registry = registry();
    let impact = registry.classify(&paths(&["crates/server/src/lib.rs"]));
    let pr = registry.plan(Cadence::Pr, &impact.suites).unwrap();
    assert!(!pr.jobs["qualification"], "pull requests skip the tier");
    assert!(!pr.gates.contains(&"test-source-qualification".into()));
    let ci = registry.plan(Cadence::Ci, &impact.suites).unwrap();
    assert!(ci.jobs["qualification"], "pushes to dev run the tier");
    assert_eq!(
        registry.jobs["qualification"],
        ["test-source-qualification"]
    );
    // The nightly does not repeat it: a serial copy of the push jobs failed
    // every night for two weeks while the same tier ran on every push.
    let nightly = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.github/workflows/nightly.yml"),
    )
    .expect("nightly workflow");
    assert!(!nightly.contains("make test-source-qualification"));
    let nightly_plan = registry.plan(Cadence::Nightly, &impact.suites).unwrap();
    assert!(
        !nightly_plan
            .gates
            .contains(&"test-source-qualification".into())
    );
}

#[test]
fn the_nightly_cadence_lists_exactly_the_gates_the_nightly_workflow_runs() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let problems = crate::gates::pins::nightly_cadence(&root).expect("pin");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_exhaustive_job_runs_after_merge_and_never_on_pull_requests() {
    let registry = registry();
    let impact = registry.classify(&paths(&["crates/map/src/lib.rs"]));
    let pr = registry.plan(Cadence::Pr, &impact.suites).unwrap();
    assert!(!pr.jobs["exhaustive"], "pull requests skip the tier");
    assert!(!pr.gates.contains(&"test-exhaustive".into()));
    let ci = registry.plan(Cadence::Ci, &impact.suites).unwrap();
    assert!(ci.jobs["exhaustive"], "pushes to dev run the tier");
    assert_eq!(
        registry.jobs["exhaustive"],
        ["test-exhaustive", "test-league"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let nightly = std::fs::read_to_string(root.join(".github/workflows/nightly.yml")).unwrap();
    let workflow = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
    assert!(workflow.contains("run: make test-exhaustive"));
    assert!(workflow.contains("run: make test-league"));
    let benchmark = super::ci_setup::read(".github/workflows/benchmark-nightly.yml");
    assert!(workflow_job(&benchmark, "league-check").contains("run: make test-league"));
    // Pushes to dev run the tier; the nightly keeps no copy of it.
    let nightly_plan = registry.plan(Cadence::Nightly, &impact.suites).unwrap();
    for gate in ["test-exhaustive", "test-league"] {
        assert!(!nightly.contains(&format!("make {gate}")), "{gate}");
        assert!(!nightly_plan.gates.contains(&gate.into()), "{gate}");
    }
}

#[test]
fn running_dev_builds_and_main_promotions_finish_while_prs_cancel() {
    let workflow = workflow();
    let concurrency = workflow
        .split_once("\nconcurrency:\n")
        .unwrap()
        .1
        .split_once("\njobs:\n")
        .unwrap()
        .0;
    // The daily full run has its own group: a push cannot cancel it and it blocks no push.
    assert!(concurrency.contains(
        "group: validation-${{ github.workflow }}-${{ format('{0}-{1}', github.event_name, github.ref) }}"
    ));
    // PRs use refs/pull/<number>/merge, including release/* -> main PRs.
    // Pushes only trigger for dev/main; a release/* dispatch still cancels.
    assert!(concurrency.contains(
        "cancel-in-progress: ${{ github.ref != 'refs/heads/dev' && github.ref != 'refs/heads/main' }}"
    ));
    assert!(workflow.contains("branches: [dev, main]"));
}

#[test]
fn the_daily_full_run_selects_everything_and_publishes_nothing() {
    let workflow = workflow();
    let triggers = workflow.split_once("\npermissions:").unwrap().0;
    assert!(
        triggers.contains("  schedule:\n    - cron: '13 4 * * *'"),
        "{triggers}"
    );
    // No base: the cadence is `ci`, so every job runs, the post-merge tiers included.
    let registry = registry();
    let impact = registry.classify(&[]);
    let full = registry.plan(Cadence::Ci, &impact.suites).unwrap();
    for job in [
        "native-coverage",
        "qualification",
        "exhaustive",
        "e2e",
        "browser",
    ] {
        assert!(full.jobs[job], "{job}");
    }
    // The three jobs that publish or promote never run on the schedule.
    for (job, event) in [
        (
            "dev-artifacts",
            "github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/dev' && inputs.release",
        ),
        (
            "release-candidate",
            "github.event_name == 'pull_request' && github.base_ref == 'main'",
        ),
        (
            "main-promotion",
            "github.event_name == 'push' && github.ref == 'refs/heads/main'",
        ),
    ] {
        let text = workflow_job(&workflow, job);
        let condition = text
            .split_once("if:")
            .unwrap()
            .1
            .split("needs:")
            .next()
            .unwrap();
        assert!(
            condition.contains(event) && !condition.contains("schedule"),
            "{job}: {condition}"
        );
    }
}

#[test]
fn dev_artifacts_reuses_required_evidence_and_only_builds_verifies_and_publishes() {
    let workflow = workflow();
    let dev = workflow_job(&workflow, "dev-artifacts");
    assert!(dev.contains("needs: required"));
    assert!(dev.contains("github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/dev' && inputs.release"));
    let commands: Vec<_> = dev
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("run: make ")
                .or_else(|| line.trim().strip_prefix("- run: make "))
        })
        .collect();
    assert_eq!(
        commands,
        [
            "bootstrap",
            "release-build",
            "release-verify",
            "release-publish"
        ]
    );

    let coverage = workflow_job(&workflow, "native-coverage");
    assert!(coverage.contains("run: make coverage"));
    assert!(coverage.contains("name: native-coverage-report, path: reports/coverage/"));
    assert!(!coverage.contains("release-e2e-evidence"));
    let combined = workflow_job(&workflow, "e2e");
    assert!(combined.contains("github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/dev' && inputs.release"));
    let upload = combined
        .split_once("name: release-e2e-evidence,")
        .unwrap()
        .1;
    assert!(upload.contains("path: reports/e2e/pass.json"));
    assert!(upload.contains("if-no-files-found: error"));
    let performance = workflow_job(&workflow, "target-performance");
    assert!(performance.contains("run: make perf-bundle"));
    assert!(performance.contains("name: performance-report, path: reports/perf/"));
    assert_eq!(dev.matches("uses: actions/download-artifact@").count(), 2);
    for (artifact, path) in [
        ("release-e2e-evidence", "reports/e2e/"),
        ("performance-report", "reports/perf/"),
    ] {
        let transfer = format!("name: {artifact}, path: {path}");
        assert!(dev.find(&transfer).unwrap() < dev.find("run: make release-build").unwrap());
    }
    // download-artifact defaults to the current run/repository. No cross-run
    // fallback may turn missing current evidence into a passing release.
    for forbidden in [
        "run-id:",
        "repository:",
        "github-token:",
        "continue-on-error:",
    ] {
        assert!(!dev.contains(forbidden), "{forbidden}");
    }
    for output in [
        "name: Server SBOM",
        "name: Browser SBOM",
        "name: Static bundle SBOM",
        "name: Attest server provenance",
        "name: Attest browser provenance",
        "name: Attest server SBOM",
        "name: Attest browser SBOM",
        "name: Attest static bundle",
        "name: Attest published manifest",
        "gh release create",
        "name: dev-release-diagnostics",
    ] {
        assert!(dev.contains(output), "{output}");
    }
}
