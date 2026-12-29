use super::{Run, container_name, docker_args};

fn args(specs: &[String], nightly: bool) -> Vec<String> {
    let root = tempfile::tempdir().expect("root");
    std::fs::create_dir_all(root.path().join("browser/node_modules")).expect("modules");
    let run = Run {
        root: root.path(),
        base_url: "http://127.0.0.1:4000".into(),
        container: "name".into(),
        landscape_hash: "hash",
        nightly,
        specs,
    };
    docker_args(&run).expect("arguments")
}

fn tail(args: &[String], count: usize) -> Vec<&str> {
    args[args.len() - count..]
        .iter()
        .map(String::as_str)
        .collect()
}

#[test]
fn the_container_carries_the_boot_gap_it_started_at() {
    let args = args(&[], false);
    let label = args
        .windows(2)
        .find(|pair| pair[0] == "--label")
        .map(|pair| pair[1].as_str())
        .expect("a label");
    assert!(label.starts_with("aoe.harness-boot-gap="), "{label}");
}

#[test]
fn every_option_keeps_its_own_value_and_the_image_follows_them() {
    let args = args(&[], false);
    for (index, arg) in args.iter().enumerate() {
        if arg == "-e" {
            let value = args.get(index + 1).map_or("", String::as_str);
            assert!(
                value.contains('='),
                "-e takes NAME=value, not {value:?}: {args:?}"
            );
        }
    }
    let image = args
        .iter()
        .position(|arg| arg == "xvfb-run")
        .expect("the command");
    assert_eq!(args[image - 1], "aoeworld/browser-tools:1.65.1", "{args:?}");
    assert_eq!(args[image - 3], "-w", "{args:?}");
}

#[test]
fn one_server_and_the_game_flow_run_without_shards_or_retries() {
    let args = args(&[], false);
    assert!(args.contains(&"AOE_BASE_URL=http://127.0.0.1:4000".to_owned()));
    assert!(args.contains(&r"/tests/play\.spec\.ts$".to_owned()));
    assert!(
        !args
            .iter()
            .any(|arg| arg.starts_with("--shard") || arg.starts_with("--retries"))
    );
    assert_eq!(container_name(7, 9), "aoeworld-e2e-7-9");
}

#[test]
fn a_filtered_run_passes_its_resolved_specs_after_the_json_reporter() {
    let specs = ["tests/play.spec.ts".to_owned()];
    assert_eq!(
        tail(&args(&specs, false), 3),
        ["--", "--reporter=json", "tests/play.spec.ts"]
    );
}

#[test]
fn the_daily_run_includes_the_game_and_the_regressions() {
    let daily = args(&[], true);
    assert_eq!(
        tail(&daily, 2),
        [
            r"/tests/play\.spec\.ts$",
            r"/tests/village/(castle/spies|hud/layout)\.play\.spec\.ts$"
        ]
    );
}
