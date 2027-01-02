//! Audits guard the launch boundaries, including containers outside registry gates.
use std::{
    fs,
    path::{Path, PathBuf},
};

fn root() -> PathBuf {
    option_env!("CARGO_MANIFEST_DIR").map_or_else(
        || std::env::current_dir().unwrap(),
        |dir| Path::new(dir).join("../.."),
    )
}

fn files() -> Vec<(PathBuf, String)> {
    let root = root();
    let mut paths = vec![root.join("Makefile")];
    paths.extend(
        fs::read_dir(root.join("make"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "mk")),
    );
    paths
        .into_iter()
        .map(|p| {
            let text = fs::read_to_string(&p).unwrap();
            (p, text)
        })
        .collect()
}

#[test]
fn every_make_workload_container_has_shared_caps_and_immediate_admission() {
    for (path, text) in files() {
        let text = text.replace("\\\n", " ");
        for line in text
            .lines()
            .filter(|line| line.contains("docker run") && !line.trim_start().starts_with('#'))
        {
            if path.ends_with("resources.mk") {
                // The compiler of the std-only launcher cannot invoke that launcher yet.
                for flag in ["--memory=256m", "--memory-swap=256m", "--cpu-shares="] {
                    assert!(line.contains(flag), "{}: {line}", path.display());
                }
            } else {
                assert!(
                    line.contains("$(RESOURCE_RUN)"),
                    "no admission: {}: {line}",
                    path.display()
                );
                assert!(
                    ["$(RESOURCE_CAP)", "$(HOSTED_CAP)", "$(DOCKER_RUN)"]
                        .iter()
                        .any(|caps| line.contains(caps)),
                    "no caps: {}: {line}",
                    path.display()
                );
            }
            assert!(
                !line.contains("--cpus"),
                "CPU quota: {}: {line}",
                path.display()
            );
        }
    }
    assert!(
        fs::read_to_string(root().join("Makefile"))
            .unwrap()
            .contains("RESOURCE_CAP := $(file <gates/container.args)")
    );
}

#[test]
fn only_four_jobs_of_a_hosted_runner_have_the_larger_container() {
    let makefile = fs::read_to_string(root().join("Makefile")).unwrap();
    assert!(makefile.contains(
        "HOSTED_CAP := $(if $(filter true,$(GITHUB_ACTIONS)),$(file <gates/container-hosted.args),$(RESOURCE_CAP))"
    ));
    let files = files();
    let users: Vec<_> = files
        .iter()
        .flat_map(|(_, text)| text.lines())
        .filter(|line| line.contains("$(HOSTED_CAP)"))
        .collect();
    // The unit leg, the build of the coverage run, the film of the nightly game and the pictures
    // of the contests, which a server and a browser make in one container as well.
    let allowed = [
        "preflight --part unit",
        "llvm-cov nextest",
        "night/game/shoot.mjs",
        "night/game/scenes.mjs",
    ];
    assert_eq!(users.len(), allowed.len(), "{users:?}");
    for job in allowed {
        assert!(users.iter().any(|line| line.contains(job)), "{job}");
    }
    // Same policy, more memory: below the runner's 16 GB, no swap, no CPU quota.
    let caps = fs::read_to_string(root().join("gates/container-hosted.args")).unwrap();
    assert_eq!(
        caps.trim(),
        "--memory=12g --memory-swap=12g --cpu-shares=1024 -e CARGO_BUILD_JOBS=4"
    );
}

#[test]
fn long_make_targets_acquire_before_workload_prerequisites_and_recipes() {
    // Every rule whose recipe takes a long slot is the list; the Make pre-check
    // must name exactly those goals, so neither can drift from the other. The
    // owning rule counts, not the launcher's argument, which a copy could keep.
    let files = files();
    let mut long = Vec::new();
    for (_, text) in &files {
        let mut rule = "";
        for line in text.lines() {
            if let Some(recipe) = line.strip_prefix('\t') {
                if recipe.contains("$(RESOURCE_LONG)") {
                    long.extend(rule.split_whitespace());
                }
            } else if let Some((targets, _)) = line.split_once(':')
                && !line.contains('=')
                && !line.starts_with('#')
            {
                rule = targets;
            }
        }
    }
    long.sort_unstable();
    long.dedup();
    // A cached harness can predate the heavy native job classification.
    for target in [
        "map-test",
        "geodata-test",
        "test-navigation-perf",
        "waste-bench",
    ] {
        assert!(long.contains(&target), "{target} must use the long runner");
    }
    let resources = fs::read_to_string(root().join("make/resources.mk")).unwrap();
    let mut guarded: Vec<_> = resources
        .lines()
        .find_map(|line| line.strip_prefix("LONG_GOALS := "))
        .unwrap()
        .split_whitespace()
        .collect();
    guarded.sort_unstable();
    assert_eq!(
        guarded, long,
        "LONG_GOALS must name every $(RESOURCE_LONG) recipe"
    );
    for target in long {
        let prefix = format!("{target}:");
        let (_, text) = files
            .iter()
            .find(|(_, text)| text.lines().any(|line| line.starts_with(&prefix)))
            .unwrap();
        let mut lines = text.lines().skip_while(|line| !line.starts_with(&prefix));
        let declaration = lines.next().unwrap();
        assert_eq!(
            declaration,
            format!("{target}: resource-bootstrap"),
            "{target}: prerequisites must run inside admission"
        );
        let recipe = lines.next().unwrap();
        assert!(
            recipe.contains(&format!("$(RESOURCE_LONG) {target} -- ")),
            "{target}: {recipe}"
        );
    }
}

#[test]
fn resource_bootstrap_builds_the_tool_image_before_using_it() {
    let output = std::process::Command::new("make")
        .current_dir(root())
        .args(["-n", "-B", ".cache/resource-runner"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let plan = String::from_utf8(output.stdout).unwrap();
    let build = plan
        .find("-f docker/rust-tools.Dockerfile")
        .expect("tool image build");
    let compile = plan.find("rustc --edition=2024").expect("runner compile");
    assert!(build < compile, "{plan}");
    assert!(!String::from_utf8_lossy(&output.stderr).contains("Circular"));
}

#[test]
fn browser_wrapper_observes_cgroup_events_before_container_removal() {
    let text = fs::read_to_string(root().join("Makefile")).unwrap();
    let wrapper = text
        .lines()
        .find(|line| line.starts_with("BROWSER_RUN :="))
        .unwrap();
    assert!(
        wrapper.ends_with("$(BROWSER_IMAGE) $(RESOURCE_OBSERVER)"),
        "{wrapper}"
    );
}

#[test]
fn only_save_replay_counter_targets_request_perfmon() {
    let text = fs::read_to_string(root().join("make/profiling.mk")).unwrap();
    for target in ["save-replay-steps:", "save-replay-counter-check:"] {
        let recipe = text
            .lines()
            .skip_while(|line| *line != target)
            .nth(1)
            .unwrap();
        assert!(recipe.contains("--cap-add PERFMON"), "{target}: {recipe}");
        assert!(!recipe.contains("seccomp=unconfined"));
    }
    let makefile = fs::read_to_string(root().join("Makefile")).unwrap();
    assert!(!makefile.contains("--cap-add PERFMON"));
}

#[test]
fn save_replay_isolates_cargo_artifacts_from_shared_worktree_targets() {
    let text = fs::read_to_string(root().join("make/profiling.mk")).unwrap();
    let recipe = text
        .lines()
        .skip_while(|line| *line != "save-replay-steps:")
        .nth(1)
        .unwrap();
    assert!(
        recipe.contains("CARGO_TARGET_DIR=$(ROOT)/.cache/save-replay/target"),
        "{recipe}"
    );
}

#[test]
fn waste_callgrind_has_no_short_launch_path() {
    let profiling = fs::read_to_string(root().join("make/profiling.mk")).unwrap();
    let launch = profiling
        .lines()
        .find(|l| l.contains("--bench waste"))
        .unwrap();
    assert!(launch.starts_with("\t@$(RESOURCE_LONG) waste-bench -- $(RESOURCE_RUN)"));
    assert!(!profiling.contains("waste-count:"));
}

/// Two jobs compile aoe-simulation or aoe-harness beside its own test build, which passes the
/// 4 GiB of the container (#1405, #2666, #2674).
#[test]
fn every_make_test_build_of_a_heavy_crate_compiles_one_crate_at_a_time() {
    let mut found = 0;
    for (path, text) in files() {
        for line in text.lines().filter(|line| {
            (line.contains("cargo test ") || line.contains("cargo nextest run "))
                && [
                    "-p aoe-simulation",
                    "-p aoe-server",
                    "-p aoe-harness",
                    "$$AOE_NATIVE_TEST_PACKAGE",
                ]
                .iter()
                .any(|heavy| line.contains(heavy))
        }) {
            found += 1;
            assert!(
                line.contains(" --build-jobs 1 ") || line.contains(" --jobs 1 "),
                "{}: {line}",
                path.display()
            );
        }
    }
    assert!(found >= 10, "{found}");
}

/// Without the observer a build the kernel killed for memory ends in an error that says nothing.
/// Recipes start most containers through a variable, so each one is read with its variables.
#[test]
fn every_container_that_compiles_reports_a_memory_kill() {
    let texts: Vec<_> = files()
        .into_iter()
        .map(|(path, text)| (path, text.replace("\\\n", " ")))
        .collect();
    let containers: Vec<(String, &str)> = texts
        .iter()
        .flat_map(|(_, text)| text.lines())
        .filter(|line| !line.starts_with(['\t', '#']))
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.trim_end_matches([' ', ':', '?']), value))
        .filter(|(name, _)| *name != "RESOURCE_OBSERVER")
        .map(|(name, value)| (format!("$({name})"), value))
        .collect();
    let expand = |line: &str| {
        let mut line = line.to_owned();
        // A container is at most a variable of a variable of a variable.
        for _ in 0..4 {
            for (name, value) in &containers {
                if value.contains("docker run")
                    || value.contains("_RUN)")
                    || value.contains("_BASE)")
                {
                    line = line.replace(name, value);
                }
            }
        }
        line
    };
    let mut through_a_variable = 0;
    for (path, text) in &texts {
        for line in text.lines().filter(|line| line.starts_with('\t')) {
            let compiles = [
                "build", "run", "test", "nextest", "llvm-cov", "clippy", "check",
            ]
            .iter()
            .any(|command| line.contains(&format!(" cargo {command} ")));
            let whole = expand(line);
            if !compiles || !whole.contains("docker run") {
                continue;
            }
            through_a_variable += usize::from(!line.contains("docker run"));
            assert_eq!(
                whole.matches("$(RESOURCE_OBSERVER)").count(),
                1,
                "{}: {line}",
                path.display()
            );
        }
    }
    assert!(through_a_variable >= 40, "{through_a_variable}");
}

#[test]
fn make_help_prints_every_line_it_holds() {
    let output = std::process::Command::new("make")
        .current_dir(root())
        .args(["--no-print-directory", "help"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let held = fs::read_to_string(root().join("make/help.mk"))
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("\t@echo "))
        .count();
    let printed = String::from_utf8(output.stdout).unwrap().lines().count();
    assert_eq!(printed, held);
}

#[test]
fn frame_benchmark_builds_the_release_server_one_crate_at_a_time() {
    let text = fs::read_to_string(root().join("make/profiling.mk")).unwrap();
    let server = text
        .split_once("client-frame-bench-build: job-bootstrap")
        .unwrap()
        .1
        .lines()
        .skip(1)
        .take_while(|line| !line.is_empty())
        .find(|line| line.contains("-p aoe-server"))
        .unwrap();
    assert!(server.contains("--jobs 1 "), "{server}");
}
