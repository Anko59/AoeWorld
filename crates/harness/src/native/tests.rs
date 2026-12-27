use super::*;
mod part;
use crate::{
    gates::scopes::{Kind, Snapshot},
    process::{Cancellation, CaptureExit, capture_in},
};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

const TOKEN: &str = "AOE-INTEGRITY-CANARY-v1";
const SUCCESS: &str = "AOE-NATIVE-SUCCESS-OUTPUT-v1";
const TEST_NAME: &str = "tests::a_known_marker_assertion";
const GOOD: &str = "pub fn marker() -> u32 { 1 }\n";
const BAD: &str = "pub fn marker() -> u32 { 2 }\n";
const TESTS: &str = r#"    #[test]
    fn a_known_marker_assertion() {
        if crate::marker() != 1 {
            eprintln!("{}", "N".repeat(70 * 1024));
        }
        assert_eq!(crate::marker(), 1, "AOE-INTEGRITY-CANARY-v1");
    }
    #[test]
    fn z_success_output() { println!("AOE-NATIVE-SUCCESS-OUTPUT-v1"); }
    #[test]
    fn z_valid_marker_type() { let _: u32 = crate::marker(); }
    #[test]
    fn z_independent_arithmetic() { assert_eq!(2_u32.checked_add(3), Some(5)); }
"#;

/// Remove the bounded failure log that `process::retain` writes under this workspace.
struct RetainedProcessLog(std::path::PathBuf);

impl RetainedProcessLog {
    fn new(path: &str) -> Self {
        let path = std::path::PathBuf::from(path);
        let current = std::env::current_dir().unwrap();
        let workspace = current
            .ancestors()
            .find(|ancestor| {
                fs::read_to_string(ancestor.join("Cargo.toml"))
                    .is_ok_and(|manifest| manifest.lines().any(|line| line.trim() == "[workspace]"))
            })
            .unwrap_or(current.as_path());
        let expected_directory = workspace.join("reports/process");
        assert_eq!(path.parent(), Some(expected_directory.as_path()));
        let name = path.file_name().and_then(|name| name.to_str()).unwrap();
        assert!(name.starts_with("cargo-") && name.ends_with(".log"));
        Self(path)
    }
}

impl Drop for RetainedProcessLog {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn git(root: &Path, args: &[&str], input: Option<&[u8]>) -> String {
    let mut command = Command::new("git");
    command
        .current_dir(root)
        .args(["--no-replace-objects", "-c", "core.fsmonitor=false"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, _) in std::env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"GIT_") {
            command.env_remove(name);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_OPTIONAL_LOCKS", "0");
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command.spawn().unwrap();
    if let Some(bytes) = input {
        child.stdin.take().unwrap().write_all(bytes).unwrap();
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}

fn fixture() -> (tempfile::TempDir, String) {
    let owner = tempfile::tempdir().unwrap();
    let root = owner.path();
    git(root, &["init", "-q"], None);
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join(".gitignore"), ".cache/\ntarget/\n").unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname=\"aoe-native-canary\"\nversion=\"0.1.0\"\nedition=\"2024\"\n[workspace]\n",
    )
    .unwrap();
    fs::write(
        root.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"aoe-native-canary\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), GOOD).unwrap();
    fs::write(root.join("src/tests.rs"), TESTS).unwrap();
    // Keep test bytes independent of the production-only staged mutation.
    fs::write(
        root.join("src/lib.rs"),
        format!("{GOOD}#[cfg(test)] mod tests;\n"),
    )
    .unwrap();
    git(root, &["add", "."], None);
    let tree = git(root, &["write-tree"], None);
    let raw = format!(
        "tree {tree}\nauthor Fixture <fixture@example.invalid> 1 +0000\ncommitter Fixture <fixture@example.invalid> 1 +0000\n\nnative canary\n"
    );
    let oid = git(
        root,
        &["hash-object", "-t", "commit", "-w", "--stdin"],
        Some(raw.as_bytes()),
    );
    git(root, &["update-ref", "HEAD", &oid], None);
    (owner, oid)
}

#[test]
fn fixed_policy_preserves_workspace_locked_no_fail_fast_and_six_hundred_seconds() {
    assert_eq!(
        ARGS,
        &[
            "nextest",
            "run",
            "--workspace",
            "--locked",
            "--no-fail-fast",
            "--failure-output",
            "final",
            "--success-output",
            "never"
        ]
    );
    assert_eq!(BUDGET, Duration::from_secs(600));
}

#[test]
fn real_assertion_canary_rejects_compiled_staged_mutation_and_retains_noisy_failure() {
    let (owner, oid) = fixture();
    let root = owner.path();
    let target = tempfile::tempdir().unwrap();
    let target_path = target.path().to_str().unwrap();
    let mut environment = [
        ("CARGO_TARGET_DIR", target_path),
        ("CARGO_NET_OFFLINE", "true"),
        ("NEXTEST_SUCCESS_OUTPUT", "immediate"),
        ("NEXTEST_FAILURE_OUTPUT", "never"),
        // Inherited from the coverage run, whose profile the fixture's workspace does not have.
        ("NEXTEST_PROFILE", "default"),
    ];
    let source = fs::read(root.join("src/lib.rs")).unwrap();
    let tests = fs::read(root.join("src/tests.rs")).unwrap();
    let lock = fs::read(root.join("Cargo.lock")).unwrap();
    let baseline = Snapshot::prepare_independent(root, Kind::Commit(oid)).unwrap();
    baseline
        .run_checked(|checkout| {
            run_in(checkout, &environment)?;
            Ok(())
        })
        .expect("actual passing baseline is required before counting a canary catch");
    let positive = baseline
        .run_checked(|checkout| {
            Ok(capture_in(
                checkout,
                "cargo",
                ARGS,
                &environment,
                BUDGET,
                &Cancellation::default(),
            ))
        })
        .unwrap();
    assert!(matches!(positive.exit, CaptureExit::Success));
    assert!(!String::from_utf8_lossy(&positive.stdout).contains(SUCCESS));
    assert!(!String::from_utf8_lossy(&positive.stderr).contains(SUCCESS));

    fs::write(
        root.join("src/lib.rs"),
        format!("{BAD}#[cfg(test)] mod tests;\n"),
    )
    .unwrap();
    git(root, &["add", "src/lib.rs"], None);
    fs::write(root.join("src/lib.rs"), &source).unwrap();
    let index = fs::read(root.join(".git/index")).unwrap();
    let snapshot = Snapshot::prepare(root, Kind::Index).unwrap();
    // Distinct source projections must not borrow each other's build artifacts.
    let mutated_target = tempfile::tempdir().unwrap();
    environment[0].1 = mutated_target.path().to_str().unwrap();
    let error = snapshot
        .run_checked(|checkout| {
            run_in(checkout, &environment)?;
            Ok(())
        })
        .unwrap_err();
    let error = error
        .downcast_ref::<ProcessError>()
        .expect("real test command must fail with an exit, not an unavailable tool");
    let log = match error {
        ProcessError::Exit { log, .. }
        | ProcessError::Deadline { log, .. }
        | ProcessError::Cancelled { log, .. } => log,
        _ => panic!("native canary did not retain captured process output"),
    };
    let retained_log = RetainedProcessLog::new(log);
    let retained_path = retained_log.0.clone();
    let ProcessError::Exit { code, .. } = error else {
        panic!("not an actual native test exit")
    };
    assert!(code.is_some_and(|code| code != 0));
    let retained = fs::read(&retained_log.0).unwrap();
    let text = String::from_utf8_lossy(&retained);
    assert!(text.contains("[output capture truncated]"));
    assert!(text.contains(TOKEN));
    assert!(text.contains(TEST_NAME));
    assert!(text.contains("assertion `left == right` failed"));
    assert!(!text.contains("could not compile"));
    assert!(!text.contains(SUCCESS));
    assert!(retained.len() <= 2 * 64 * 1024 + 128);

    let captured = snapshot
        .run_checked(|checkout| {
            Ok(capture_in(
                checkout,
                "cargo",
                ARGS,
                &environment,
                BUDGET,
                &Cancellation::default(),
            ))
        })
        .unwrap();
    assert!(matches!(captured.exit, CaptureExit::Failed(Some(code)) if code != 0));
    assert!(captured.truncated);
    assert!(captured.stdout.len() <= 64 * 1024);
    assert!(captured.stderr.len() <= 64 * 1024);
    let tail = String::from_utf8_lossy(&captured.stderr);
    assert!(tail.contains(TOKEN));
    assert!(tail.contains(TEST_NAME));
    assert!(tail.contains("assertion `left == right` failed"));
    snapshot.verify_source().unwrap();
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read(root.join("src/lib.rs")).unwrap(), source);
    assert_eq!(fs::read(root.join("src/tests.rs")).unwrap(), tests);
    assert_eq!(fs::read(root.join("Cargo.lock")).unwrap(), lock);
    let working_target = tempfile::tempdir().unwrap();
    environment[0].1 = working_target.path().to_str().unwrap();
    run_in(root, &environment).expect("unmutated working source remains a passing control");
    snapshot.verify_source().unwrap();
    drop(retained_log);
    assert!(!retained_path.exists());
}

#[test]
fn the_wasm_check_compiles_the_test_targets_of_every_wasm_package() {
    let args = wasm_check_args();
    assert_eq!(
        &args[..5],
        [
            "check",
            "--locked",
            "--target",
            "wasm32-unknown-unknown",
            "--tests"
        ]
    );
    let packages: Vec<&str> = args[5..]
        .chunks(2)
        .inspect(|pair| assert_eq!(pair[0], "-p"))
        .map(|pair| pair[1])
        .collect();
    assert_eq!(packages, crate::wasm_test::packages());
    assert!(packages.contains(&"aoe-client") && packages.contains(&"aoe-rendering"));
}

#[test]
fn compiler_jobs_fit_the_memory_limit_of_the_container() {
    use super::build_jobs;
    // 4 GiB, the shared cap, and no known limit: two jobs, one when aoe-harness is built.
    for limit in [Some(4), None] {
        assert_eq!(build_jobs(None, limit, false), 2);
        assert_eq!(build_jobs(Some("4"), limit, false), 2);
        assert_eq!(build_jobs(Some("1"), limit, false), 1);
        assert_eq!(build_jobs(Some("0"), limit, false), 1);
        assert_eq!(build_jobs(Some("many"), limit, false), 2);
        assert_eq!(build_jobs(Some("4"), limit, true), 1);
    }
    // The hosted runner's container; the inherited number stays the upper bound.
    assert_eq!(build_jobs(Some("4"), Some(12), true), 3);
    assert_eq!(build_jobs(Some("4"), Some(12), false), 4);
    assert_eq!(build_jobs(Some("1"), Some(12), true), 1);
    assert_eq!(build_jobs(Some("4"), Some(1), true), 1);
}

#[test]
fn a_tier_builds_only_its_own_packages_and_fails_when_nothing_matches() {
    let args = super::tier_args(&["aoe-geodata", "aoe-map"], "test(=a)");
    assert_eq!(
        args,
        [
            "nextest",
            "run",
            "-p",
            "aoe-geodata",
            "-p",
            "aoe-map",
            "--locked",
            "--no-fail-fast",
            "--failure-output",
            "final",
            "--success-output",
            "never",
            "--no-tests",
            "fail",
            "-E",
            "test(=a)"
        ]
    );
    assert!(!args.contains(&"--workspace"));
}

/// The harness tests set `PATH` and other process-global variables around fake `git`, `gh`
/// and agent binaries, so threads of one process race: `cargo test` failed `ship::` tests
/// in 8 of 10 runs. Nextest gives each test its own process, as `test-unit` and coverage
/// run them; the two local harness targets must do the same.
#[test]
fn the_harness_test_targets_run_one_process_per_test() {
    let make = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../make/jobs.mk"),
    )
    .unwrap();
    for recipe in ["\ntest-harness-steps:", "\ntest-harness-focused:"] {
        let body = make.split_once(recipe).expect(recipe).1;
        let body = body.split("\n\n").next().unwrap();
        assert!(
            body.contains("cargo nextest run --locked -p aoe-harness --build-jobs 1"),
            "{recipe}: {body}"
        );
        assert!(!body.contains("cargo test"), "{recipe}: {body}");
    }
}

/// Two jobs compiled aoe-simulation and its test build at once, and the kernel killed them at
/// the 4 GiB cap of the container in 3 of 3 builds (2026-12-25); one job peaked at 2.8 GiB.
#[test]
fn the_focused_native_tests_build_one_crate_at_a_time() {
    let make = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../make/jobs.mk"),
    )
    .unwrap();
    let body = make.split_once("\ntest-native-focused:").expect("target").1;
    let body = body.split("\n\n").next().unwrap();
    assert!(body.contains(" --build-jobs 1 "), "{body}");
}

/// The unit leg's budgets guard a hang; they never judge runner speed. Measured on 120 runs
/// of `ci.yml` (2026-11-30): the whole unit job took at most 21.6 min when it passed, and
/// five runs were killed by a 1200 s cargo deadline while still making progress.
#[test]
fn the_unit_budget_exceeds_every_measured_passing_run_and_fits_the_job_timeout() {
    const SLOWEST_PASSING_JOB_SECONDS: u64 = 21 * 60 + 36;
    let budget = UNIT_BUDGET.as_secs();
    assert!(budget * 10 >= 18 * SLOWEST_PASSING_JOB_SECONDS, "{budget}");
    let workflow = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml"),
    )
    .unwrap();
    let job = workflow.split_once("\n  static:").expect("static job").1;
    let timeout: u64 = job
        .lines()
        .find_map(|line| line.trim().strip_prefix("timeout-minutes:"))
        .expect("static timeout")
        .trim()
        .parse()
        .unwrap();
    assert!(
        budget + BUDGET.as_secs() + 600 <= timeout * 60,
        "{budget} s, the doctest budget and 10 min of setup must end before the job's {timeout} min"
    );
}

/// One hung test ends and is named after its own limit, before the overall budget. The limit
/// leaves room over the slowest test of the source-qualification tier, which runs under the same
/// file (the AI relic skirmish: 516 s); the tier's benchmark and timing tests, one of them
/// observed at 1244 s, have a longer limit that stays under the tier's budget.
#[test]
fn a_hung_test_is_ended_by_a_per_test_limit_between_the_slowest_test_and_the_budget() {
    let config = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/nextest.toml"),
    )
    .unwrap();
    let value: toml::Table = toml::from_str(&config).unwrap();
    let slow = &value["profile"]["default"]["slow-timeout"];
    let period = slow["period"]
        .as_str()
        .unwrap()
        .trim_end_matches('s')
        .parse::<u64>()
        .unwrap();
    let after = slow["terminate-after"].as_integer().unwrap() as u64;
    let limit = period * after;
    assert!(
        limit >= 2 * 516,
        "{limit} s leaves too little room over a 516 s test"
    );
    assert!(
        limit * 2 <= UNIT_BUDGET.as_secs(),
        "{limit} s is too close to the budget"
    );
    let tier = &value["profile"]["default"]["overrides"][0];
    assert_eq!(
        tier["filter"].as_str(),
        Some("test(/::benchmark::/) | test(/::performance::/)")
    );
    let tier_limit = 60
        * tier["slow-timeout"]["terminate-after"]
            .as_integer()
            .unwrap() as u64;
    assert!(tier_limit > 1244 && tier_limit <= 3600, "{tier_limit}");
    let coverage = &value["profile"]["coverage"]["slow-timeout"];
    assert!(
        coverage.get("terminate-after").is_none(),
        "coverage has no per-test limit"
    );
    assert_eq!(
        value["profile"]["coverage"]["fail-fast"].as_bool(),
        Some(false),
        "one failure must not hide the others for a day"
    );
}

#[test]
fn builds_including_the_harness_use_its_compiler_jobs() {
    use super::selection_build_jobs;
    let harness = ["aoe-core".to_owned(), "aoe-harness".to_owned()];
    assert_eq!(selection_build_jobs(&harness), super::jobs_here(true));
    assert_eq!(super::whole_workspace_jobs(), super::jobs_here(true));
    // The daily qualification tier builds aoe-simulation twice, as a library and as a test.
    assert!(super::tiers::SOURCE_QUALIFICATION_PACKAGES.contains(&"aoe-simulation"));
    let tier = selection_build_jobs(super::tiers::SOURCE_QUALIFICATION_PACKAGES);
    assert_eq!(tier, super::jobs_here(true));
    let light = selection_build_jobs(super::tiers::EXHAUSTIVE_PACKAGES);
    assert_eq!(light, super::jobs_here(false));
    let make = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../make/jobs.mk"),
    )
    .unwrap();
    let coverage_build = make
        .lines()
        .find(|line| line.contains("llvm-cov nextest --locked --profile coverage"))
        .unwrap();
    // The last CARGO_BUILD_JOBS wins over the one in the caps. Both values are what `build_jobs`
    // allows a build holding aoe-harness: 12 GiB on a hosted runner, 4 GiB everywhere else.
    assert!(coverage_build.contains("$(HOSTED_CAP) -e CARGO_BUILD_JOBS=$(COVERAGE_BUILD_JOBS) "));
    let hosted = build_jobs(Some("4"), Some(12), true);
    let local = build_jobs(Some("4"), Some(4), true);
    assert!(make.contains(&format!(
        "COVERAGE_BUILD_JOBS := $(if $(filter true,$(GITHUB_ACTIONS)),{hosted},{local})\n"
    )));
    // A test that builds for wasm32 cannot link the profiler library.
    assert!(coverage_build.contains(" --coverage-host-only "));
}
