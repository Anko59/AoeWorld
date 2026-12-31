use super::*;

fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]);
    command
}

#[test]
fn a_command_that_fails_says_so_and_keeps_its_last_lines_for_the_crash_line() {
    let finished = run(
        shell("for i in $(seq 1 40); do echo line$i >&2; done; exit 3"),
        Duration::from_secs(30),
    )
    .expect("ran");
    assert!(!finished.success);
    let text = finished.tail_text();
    assert!(text.ends_with("line40"), "{text}");
    assert!(
        !text.contains("line1 "),
        "only the last lines are kept: {text}"
    );
    assert!(finished.tail.len() <= 12);
}

#[test]
fn a_command_that_outlives_its_deadline_is_killed_and_says_so() {
    let started = Instant::now();
    let finished = run(shell("sleep 60"), Duration::from_secs(1)).expect("ran");
    assert!(!finished.success);
    assert!(finished.tail_text().contains("killed after 1 s"));
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_game_score_child_is_told_its_flags_and_its_own_target_directory() {
    let flags = vec!["--scenario".to_owned(), "late".to_owned()];
    let command = game_score(
        Path::new("/checkout/target/release/aoe-harness"),
        Path::new("/checkout"),
        Path::new("/checkout/target"),
        &flags,
    );
    assert_eq!(
        command.get_program(),
        "/checkout/target/release/aoe-harness"
    );
    let args: Vec<_> = command.get_args().collect();
    assert_eq!(args, ["game-score", "--scenario", "late"]);
    assert_eq!(command.get_current_dir(), Some(Path::new("/checkout")));
    let target = command
        .get_envs()
        .find(|(name, _)| *name == "CARGO_TARGET_DIR")
        .and_then(|(_, value)| value);
    assert_eq!(target, Some(std::ffi::OsStr::new("/checkout/target")));
}

#[test]
fn a_build_with_line_tables_compiles_one_crate_at_a_time() {
    let told = |line_tables, name: &str| {
        build_command(Path::new("/base"), Path::new("/base/target"), line_tables)
            .get_envs()
            .find(|(key, _)| *key == name)
            .and_then(|(_, value)| Some(value?.to_string_lossy().into_owned()))
    };
    assert_eq!(told(true, "CARGO_BUILD_JOBS").as_deref(), Some("1"));
    assert_eq!(
        told(true, "CARGO_PROFILE_RELEASE_DEBUG").as_deref(),
        Some("line-tables-only")
    );
    assert_eq!(told(false, "CARGO_BUILD_JOBS"), None);
}

#[test]
fn a_game_score_child_never_sees_the_token_that_reads_github() {
    let command = game_score(
        Path::new("/checkout/target/release/aoe-harness"),
        Path::new("/checkout"),
        Path::new("/checkout/target"),
        &[],
    );
    for token in ["GITHUB_TOKEN", "GH_TOKEN"] {
        let removed = command
            .get_envs()
            .any(|(name, value)| name == token && value.is_none());
        assert!(
            removed,
            "{token} must be removed from the child's environment"
        );
    }
}

#[test]
fn the_fault_text_says_each_error_once_and_never_more_than_a_comment_line() {
    let finished = Finished {
        seconds: 1.0,
        success: false,
        tail: vec![
            "game score: late, 100 seats".to_owned(),
            "error: headless match: invalid stored map package".to_owned(),
            "error: headless match: invalid stored map package".to_owned(),
            "error: game-score: the child at 1 workers failed".to_owned(),
        ],
    };
    assert_eq!(
        finished.fault_text(),
        "error: headless match: invalid stored map package | error: game-score: the child at 1 workers failed"
    );
    let quiet = Finished {
        seconds: 1.0,
        success: false,
        tail: vec!["killed after 1200 s".to_owned()],
    };
    assert_eq!(quiet.fault_text(), "killed after 1200 s");
    let long = Finished {
        seconds: 1.0,
        success: false,
        tail: vec![format!("error: {}", "x".repeat(2_000))],
    };
    assert_eq!(long.fault_text().chars().count(), 600);
}

#[test]
fn a_stage_is_counted_by_phase_when_the_daily_run_asks() {
    use crate::game_score::pr::ci::staged::asked;
    assert!(asked(Some("early,middle,late"), "early"));
    assert!(!asked(Some("middle,late"), "early"));
    assert!(!asked(None, "early"));
    // Counted by phase is another game entry than not.
    let staged = |asked| crate::game_score::pr::ci::staged::Staged {
        scenario: "stage-late".to_owned(),
        directory: std::path::PathBuf::from("/stages"),
        map_hash: "map".to_owned(),
        list_hash: "list".to_owned(),
        asked,
        named: None,
    };
    assert_ne!(staged(true).keyed_map(), staged(false).keyed_map());
}

#[test]
fn only_the_late_stage_gets_its_longer_deadline() {
    let flags = |scenario: &str| vec!["--scenario".to_owned(), scenario.to_owned()];
    assert_eq!(deadline(&flags("stage-late")), LATE_DEADLINE);
    assert_eq!(deadline(&flags("stage-early")), PLAY_DEADLINE);
    let counted = |scenario: &str| {
        [
            flags(scenario),
            vec!["--count-slice".to_owned(), "20".to_owned()],
        ]
        .concat()
    };
    assert_eq!(
        deadline(&counted("stage-late")),
        LATE_DEADLINE + LATE_COUNT_DEADLINE
    );
    assert_eq!(
        deadline(&counted("stage-early")),
        PLAY_DEADLINE + COUNT_DEADLINE
    );
}

/// A checkout at `root` whose own two crates say `side`, on a library outside of it. Every file is
/// older than any build: by its date alone, Cargo could take one side's program for the other's.
fn checkout(root: &Path, side: &str, outside: &Path) {
    let package = |name: &str, dependency: String| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\n{dependency}\n"
        )
    };
    let files = [
        (
            root.join("Cargo.toml"),
            "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n".to_owned(),
        ),
        (
            root.join("Cargo.lock"),
            "version = 4\n\n[[package]]\nname = \"aoe-core\"\nversion = \"0.1.0\"\ndependencies = [\n \"outside\",\n]\n\n[[package]]\nname = \"aoe-harness\"\nversion = \"0.1.0\"\ndependencies = [\n \"aoe-core\",\n]\n\n[[package]]\nname = \"outside\"\nversion = \"0.1.0\"\n".to_owned(),
        ),
        (
            root.join("crates/core/Cargo.toml"),
            package("aoe-core", format!("outside = {{ path = {outside:?} }}")),
        ),
        (
            root.join("crates/core/src/lib.rs"),
            format!("pub fn side() -> String {{ format!(\"{{}} {side}\", outside::word()) }}\n"),
        ),
        (
            root.join("crates/harness/Cargo.toml"),
            package("aoe-harness", "aoe-core = { path = \"../core\" }".to_owned()),
        ),
        (
            root.join("crates/harness/src/main.rs"),
            "fn main() { println!(\"{}\", aoe_core::side()); }\n".to_owned(),
        ),
        (outside.join("Cargo.toml"), package("outside", String::new())),
        (
            outside.join("src/lib.rs"),
            "pub fn word() -> &'static str { \"from\" }\n".to_owned(),
        ),
    ];
    for (path, text) in files {
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        fs::write(&path, text).expect("file");
        let file = fs::File::options().write(true).open(&path).expect("file");
        file.set_modified(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(978_307_200))
            .expect("old");
    }
}

#[test]
fn both_sides_of_a_job_keep_their_own_program_and_neither_is_built_twice() {
    let home = tempfile::tempdir().expect("home");
    let (branch, base) = (home.path().join("branch"), home.path().join("base"));
    let outside = home.path().join("outside");
    checkout(&branch, "the branch", &outside);
    checkout(&base, "the merge base", &outside);
    let says = |root: &Path| {
        let output = Command::new(binary(&target(root))).output().expect("ran");
        String::from_utf8(output.stdout).expect("text")
    };
    // The crates a build compiled, by its own words.
    let compiled = |root: &Path| {
        let built = build(root, &target(root), false).expect("cargo");
        assert!(built.success, "{}", built.tail_text());
        let crates = built.tail.iter().filter_map(|line| {
            let name = line.trim().strip_prefix("Compiling ")?;
            name.split(' ').next().map(str::to_owned)
        });
        crates.collect::<Vec<_>>()
    };

    // The early stage: the branch, then the merge base.
    assert_eq!(compiled(&branch), ["outside", "aoe-core", "aoe-harness"]);
    lend_libraries(&target(&branch), &target(&base)).expect("lent");
    let left = fs::read_dir(target(&base).join("release/deps")).expect("deps");
    for name in left.map(|entry| entry.expect("entry").file_name()) {
        assert!(!of_the_repository(&name.to_string_lossy()), "{name:?}");
    }
    assert_eq!(compiled(&base), ["aoe-core", "aoe-harness"]);
    assert_eq!(says(&branch), "from the branch\n");
    assert_eq!(says(&base), "from the merge base\n");

    // The middle stage of the same job.
    assert_eq!(compiled(&branch), [""; 0]);
    lend_libraries(&target(&branch), &target(&base)).expect("nothing to lend");
    assert_eq!(compiled(&base), [""; 0]);
    assert_eq!(says(&branch), "from the branch\n");
    assert_eq!(says(&base), "from the merge base\n");
}

#[test]
fn every_crate_the_harness_is_built_of_is_known_as_the_repositorys_own() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut seen = 0;
    for package in fs::read_dir(crates).expect("crates") {
        let manifest = package.expect("crate").path().join("Cargo.toml");
        let Ok(text) = fs::read_to_string(manifest) else {
            continue;
        };
        let manifest: toml::Value = toml::from_str(&text).expect("manifest");
        let name = manifest["package"]["name"].as_str().expect("a name");
        assert!(of_the_repository(name), "{name}");
        seen += 1;
    }
    assert!(seen > 10, "{seen}");
}

#[test]
fn half_a_copy_never_passes_for_a_build() {
    let home = tempfile::tempdir().expect("home");
    let (from, to) = (home.path().join("from"), home.path().join("to"));
    fs::create_dir_all(from.join("release/deps")).expect("deps");
    fs::write(from.join("release/deps/libserde-1.rlib"), "whole").expect("library");
    fs::create_dir_all(to.join("release.partial/deps")).expect("partial");
    fs::write(to.join("release.partial/deps/libold-1.rlib"), "half").expect("rest");
    lend_libraries(&from, &to).expect("lent");
    let lent = to.join("release/deps");
    assert_eq!(
        fs::read(lent.join("libserde-1.rlib")).expect("lent"),
        b"whole"
    );
    assert!(!lent.join("libold-1.rlib").exists() && !to.join("release.partial").exists());
}

#[test]
fn the_merge_base_reads_the_same_catalogue_or_is_not_compared() {
    let of = |named: Option<&str>| crate::game_score::pr::ci::staged::Staged {
        scenario: "stage-late".to_owned(),
        directory: std::path::PathBuf::from("/stages"),
        map_hash: "map".to_owned(),
        list_hash: "list".to_owned(),
        asked: false,
        named: named.map(str::to_owned),
    };
    let id = blake3::hash(b"made up").to_hex().to_string();
    let stage = |named: bool| of(named.then_some(id.as_str()));
    let (root, base) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let catalogue = "local-assets/civilisations.json";
    assert!(stage(false).opens(root.path()).is_ok());
    assert!(
        stage(true)
            .opens(root.path())
            .unwrap_err()
            .contains("no catalogue")
    );
    std::fs::create_dir_all(root.path().join("local-assets")).unwrap();
    std::fs::write(root.path().join(catalogue), "made up").unwrap();
    assert!(stage(true).opens(root.path()).is_ok());
    // A list of an earlier catalogue, after the pin has moved, is not played.
    let other = of(Some("an earlier one")).opens(root.path()).unwrap_err();
    assert!(other.contains("another catalogue"), "{other}");
    let old = stage(true).lend(root.path(), base.path()).unwrap_err();
    assert!(old.contains("older than civilisations"), "{old}");
    assert!(stage(false).lend(root.path(), base.path()).is_ok());
    assert!(!base.path().join(catalogue).exists());
    std::fs::create_dir_all(base.path().join("gates/benchmark")).unwrap();
    std::fs::write(
        base.path().join("gates/benchmark/civilisations.blake3"),
        "pin",
    )
    .unwrap();
    stage(true).lend(root.path(), base.path()).unwrap();
    assert_eq!(
        std::fs::read(base.path().join(catalogue)).unwrap(),
        b"made up"
    );
}
