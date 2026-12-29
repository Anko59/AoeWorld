//! A fresh snapshot has caps before workspace compilation, independent of long ownership.
use super::make_fixture;
use std::process::Command;

#[test]
fn e2e_parallel_setup_is_hosted_only_and_follows_disk_admission() {
    let workspace = make_fixture::workspace_named("e2e-setup-");
    for hosted in [false, true] {
        let output = Command::new("make")
            .current_dir(workspace.path())
            .args(["--dry-run", "test-e2e-steps"])
            .env_remove("MAKEFLAGS")
            .env("GITHUB_ACTIONS", hosted.to_string())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let plan = String::from_utf8(output.stdout).unwrap();
        let (before, after) = plan
            .split_once(" e2e-client e2e-server browser-deps orchestrator-tools")
            .unwrap();
        assert!(before.contains("aoe-harness' disk-precheck"), "{before}");
        assert_eq!(before.ends_with(" -j3"), hosted, "{before}");
        // The goals of the setup may print in any order; the suite starts after all of them.
        let suite = if hosted {
            "target/debug/aoe-harness test-e2e"
        } else {
            "cargo run --locked -p aoe-harness -- test-e2e"
        };
        let (setup, _) = after.split_once(suite).unwrap();
        for goal in [
            "npm ci --ignore-scripts",
            "cargo build --locked -p aoe-server",
            "cargo build --locked --target wasm32-unknown-unknown -p aoe-client",
            "target/wasm32-unknown-unknown/debug/aoe_client.wasm",
            "target/wasm32-unknown-unknown/debug/aoe_diagnostics.wasm",
        ] {
            assert!(setup.contains(goal), "{goal}: {setup}");
        }
    }
}

#[test]
fn snapshot_containers_always_have_memory_swap_and_cpu_shares_without_quotas() {
    let workspace = make_fixture::workspace_named("resource-cap-");
    assert!(!workspace.path().join("target").exists());
    for (target, cargo_command) in [
        ("job-bootstrap", Some("cargo build")),
        ("test-unit-steps", Some("cargo run")),
        ("test-game-focused", None),
        ("test-assets-de", None),
        ("test-assets-dat", None),
        ("map-test", None),
        ("geodata-test", None),
        ("test-geographic-visuals-unit", None),
        ("test-native-focused", None),
        ("test-harness-focused", None),
        ("test-navigation-perf", None),
        ("build-wasm-steps", None),
        ("fuzz-smoke-steps", None),
        ("map-generate-steps", None),
    ] {
        for inherited in [false, true] {
            let mut command = Command::new("make");
            command
                .current_dir(workspace.path())
                .env("CARGO_BUILD_JOBS", "1")
                .args(["--dry-run", target]);
            for name in [
                "MAKEFLAGS",
                "MFLAGS",
                "GNUMAKEFLAGS",
                "AOE_LONG_JOB",
                "AOE_LONG_DIR",
            ] {
                command.env_remove(name);
            }
            if inherited {
                command
                    .env("AOE_LONG_JOB", "unverified")
                    .env("AOE_LONG_DIR", "/unused");
            }
            let output = command.output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let text = String::from_utf8(output.stdout).unwrap();
            assert!(
                text.contains(include_str!("../../../../gates/container.args").trim()),
                "{target}: {text}"
            );
            assert!(text.contains("resource-runner' --run"), "{target}: {text}");
            assert!(!text.contains("--cpus"), "{target}: {text}");
            if target.ends_with("-focused") {
                assert!(text.contains("cargo nextest run --locked"), "{text}");
            }
            if !target.ends_with("-steps") && target != "job-bootstrap" {
                assert!(
                    !text.contains("cargo build --locked -p aoe-harness"),
                    "{text}"
                );
            }
            if let Some(cargo_command) = cargo_command {
                assert!(
                    text.contains(&format!("env 'CARGO_BUILD_JOBS=1' {cargo_command}")),
                    "{text}"
                );
            }
        }
    }
    assert!(!workspace.path().join("target").exists());
}

#[test]
fn load_status_needs_no_build_slot_even_when_long_jobs_fill_the_pool() {
    let workspace = make_fixture::workspace_named("load-status-");
    let dir = workspace.path().join(".git/aoe-ship");
    std::fs::create_dir(&dir).unwrap();
    let mut slot = std::fs::File::create(dir.join("long-0.lock")).unwrap();
    slot.try_lock().unwrap();
    use std::io::Write;
    let mut ship = std::fs::File::create(dir.join("ship.lock")).unwrap();
    ship.try_lock().unwrap();
    ship.write_all(br#"{"branch":"demo"}"#).unwrap();
    slot.write_all(b"private-proof\nrunning coverage").unwrap();
    std::fs::write(dir.join("ledger.jsonl"), "old\n2\n3\n4\n5\nlatest\n").unwrap();
    let output = Command::new("make")
        .current_dir(workspace.path())
        .env_remove("MAKEFLAGS")
        .env_remove("AOE_LONG_DIR")
        .env("AOE_CPU_SLOTS", "1")
        .env("AOE_LONG_SLOTS", "1")
        .arg("load-status")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let status = String::from_utf8(output.stdout).unwrap();
    for field in [
        r#"ship lock: held by {"branch":"demo"}"#,
        "MemAvailable:",
        "long job slot 0: running coverage",
        "build capacity: 1 of 1 in use",
        "  2\n",
        "  latest\n",
    ] {
        assert!(status.contains(field), "{status}");
    }
    assert!(
        !status.contains("private-proof") && !status.contains("  old\n"),
        "{status}"
    );
    assert!(!workspace.path().join("target/debug/aoe-harness").exists());
}
