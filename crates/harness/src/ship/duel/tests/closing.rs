use super::{authored, focus, green, output, scope::Scope, tree};
use crate::ship::{
    git,
    tests::{fixture, run},
};
use std::fs;

fn write(root: &std::path::Path, path: &str, text: &str) {
    fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
    fs::write(root.join(path), text).unwrap();
}

fn failed(name: &str) -> focus::CheckReport {
    focus::CheckReport {
        failed: vec![name.into()],
        ..Default::default()
    }
}

#[test]
fn mounted_and_bin_only_unit_tests_are_attributed_to_their_changed_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(root, "crates/x/Cargo.toml", "[package]\nname='aoe-x'\n");
    write(
        root,
        "crates/x/src/main.rs",
        "mod ship;\n#[cfg(test)]\n#[path = \"tests/top.rs\"]\nmod top_tests;\n",
    );
    write(
        root,
        "crates/x/src/ship/mod.rs",
        "#[cfg(test)]\n#[path = \"tests/fixes.rs\"]\nmod fixes_tests;\n",
    );
    write(
        root,
        "crates/x/src/ship/tests/fixes.rs",
        "#[test]\nfn own() {}\n",
    );
    write(root, "crates/x/src/tests/top.rs", "#[test]\nfn own() {}\n");
    for (name, path, expected) in [
        (
            "aoe-x::bin/aoe-x$ship::fixes_tests::own",
            "crates/x/src/ship/tests/fixes.rs",
            true,
        ),
        (
            "aoe-x::bin/aoe-x$ship::tests::fixes::own",
            "crates/x/src/ship/tests/fixes.rs",
            false,
        ),
        (
            "aoe-x::bin/aoe-x$top_tests::own",
            "crates/x/src/tests/top.rs",
            true,
        ),
        (
            "aoe-x::bin/other$top_tests::own",
            "crates/x/src/tests/top.rs",
            false,
        ),
        (
            "aoe-x::bin/aoe-x$ship::fixes_tests::own",
            "crates/x/src/tests/top.rs",
            false,
        ),
    ] {
        let paths = [path.to_owned()];
        assert_eq!(
            authored::has_failure(root, &paths, &failed(name)).unwrap(),
            expected,
            "{name}"
        );
    }
    // A file no crate root reaches falls back to function names and says so.
    write(root, "crates/x/src/loose.rs", "#[test]\nfn own() {}\n");
    let (accepted, notes) = authored::evidence(
        root,
        &["crates/x/src/loose.rs".into()],
        &failed("aoe-x::bin/aoe-x$generated::own"),
    )
    .unwrap();
    assert!(accepted && notes[0].contains("falling back"), "{notes:?}");
}

#[test]
fn fixtures_beside_rust_tests_are_covered_by_the_package() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/x\"]\n",
    );
    write(root, "crates/x/Cargo.toml", "[package]\nname='aoe-x'\n");
    write(root, "crates/x/tests/foo.rs", "#[test]\nfn a() {}\n");
    write(root, "crates/x/tests/fixtures/sample.json", "{}");
    let paths: Vec<String> = [
        "crates/x/tests/fixtures/sample.json",
        "crates/x/tests/foo.rs",
    ]
    .map(String::from)
    .into();
    assert_eq!(Scope::from_paths(root, &paths).unwrap().packages, ["aoe-x"]);
    let fixture_only = Scope::from_paths(root, &paths[..1]).unwrap();
    assert_eq!(fixture_only.packages, ["aoe-x"]);
    write(root, "fuzz/testdata/map.bin", "");
    let error = Scope::from_paths(root, &["fuzz/testdata/map.bin".into()]).unwrap_err();
    assert!(error.contains("unsupported focused test path"), "{error}");
}

#[test]
fn green_after_build_failure_requires_only_tests_added_this_round() {
    let (_temp, root) = fixture("true");
    let path = "crates/x/tests/check.rs";
    write(&root, "crates/x/Cargo.toml", "[package]\nname='aoe-x'\n");
    write(
        &root,
        path,
        "#[test]\n#[ignore]\nfn slow() {}\n#[cfg(unix)]\n#[test]\nfn gated() {}\n#[test]\nfn existing() {}\n",
    );
    run(&root, &["add", "."]);
    run(&root, &["commit", "-qm", "existing"]);
    let head = git::git(&root, &["rev-parse", "HEAD"]).unwrap();
    let source = fs::read_to_string(root.join(path)).unwrap();
    write(&root, path, &format!("{source}#[test]\nfn added() {{}}\n"));
    let build_red = focus::CheckReport {
        build_failed: true,
        ..Default::default()
    };
    let ran = |tests: &[&str]| focus::CheckReport {
        passed: true,
        tests: tests.iter().map(|t| format!("aoe-x::check${t}")).collect(),
        ..Default::default()
    };
    let paths = [path.to_owned()];
    assert!(green::validate(&root, &paths, Some(&head), &build_red, &ran(&["added"])).is_ok());
    let error = green::validate(&root, &paths, Some(&head), &build_red, &ran(&[])).unwrap_err();
    assert!(
        error.contains("check.rs::added") && !error.contains("slow"),
        "{error}"
    );
    assert!(
        !error.contains("gated") && !error.contains("existing"),
        "{error}"
    );
}

#[test]
fn tester_cannot_remove_playwright_specs_or_files() {
    let (_temp, root) = fixture("true");
    let old = "browser/tests/old.spec.ts";
    write(
        &root,
        old,
        "test('a', async () => {});\ntest('b', async () => {});\n",
    );
    run(&root, &["add", "."]);
    run(&root, &["commit", "-qm", "existing"]);
    let head = git::git(&root, &["rev-parse", "HEAD"]).unwrap();
    write(
        &root,
        "browser/tests/new.spec.ts",
        "test('c', async () => {});\n",
    );
    write(
        &root,
        old,
        "test('a', async () => {});\ntest('b', async () => {});\ntest('d', async () => {});\n",
    );
    assert!(tree::validate(&root, true, &head, "feature").is_ok());
    write(&root, old, "test('a', async () => {});\n");
    let error = tree::validate(&root, true, &head, "feature").unwrap_err();
    assert!(error.contains("old.spec.ts::'b'"), "{error}");
    assert_eq!(
        fs::read_to_string(root.join(old)).unwrap().lines().count(),
        2
    );
    fs::remove_file(root.join(old)).unwrap();
    write(
        &root,
        "browser/tests/new.spec.ts",
        "test('c', async () => {});\n",
    );
    let error = tree::validate(&root, true, &head, "feature").unwrap_err();
    assert!(error.contains("old.spec.ts::'a'"), "{error}");
}

#[test]
fn prune_keeps_only_the_newest_run_directories() {
    let temp = tempfile::tempdir().unwrap();
    let cache = temp.path();
    let now = std::time::SystemTime::now();
    for (name, age) in [("run-old", 30), ("run-mid", 20), ("run-new", 10)] {
        let directory = cache.join(name);
        fs::create_dir(&directory).unwrap();
        fs::File::open(&directory)
            .unwrap()
            .set_modified(now - std::time::Duration::from_secs(age))
            .unwrap();
    }
    fs::write(cache.join("scope.json"), "{}").unwrap();
    fs::create_dir(cache.join("baseline-x")).unwrap();
    output::prune(cache, 1).unwrap();
    assert!(cache.join("run-new").is_dir());
    assert!(!cache.join("run-old").exists() && !cache.join("run-mid").exists());
    assert!(cache.join("scope.json").is_file() && cache.join("baseline-x").is_dir());
    output::prune(cache, 0).unwrap();
    assert!(!cache.join("run-new").exists());
}

#[test]
fn a_pre_existing_failure_in_a_changed_file_is_not_red_evidence() {
    // The tester appended a passing test to a file that already held a
    // failing one: the only failure is untouched, so nothing the tester
    // wrote failed.
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(root, "crates/x/Cargo.toml", "[package]\nname='aoe-x'\n");
    write(
        root,
        "crates/x/tests/net.rs",
        "#[test]\nfn fetches() {}\n#[test]\nfn new_case() {}\n",
    );
    let paths = ["crates/x/tests/net.rs".to_owned()];
    let mut report = failed("aoe-x::net$fetches");
    assert!(authored::has_failure(root, &paths, &report).unwrap());
    report.untouched = vec!["aoe-x::net$fetches".into()];
    assert!(!authored::has_failure(root, &paths, &report).unwrap());
    // A failure the tester did write still counts beside it.
    report.failed.push("aoe-x::net$new_case".into());
    assert!(authored::has_failure(root, &paths, &report).unwrap());
}

#[test]
fn attribute_stacks_preserve_test_names() {
    for attributes in [
        "#[cfg(unix)] #[test]",
        "/// A documented regression.\n#[cfg(\n    unix\n)]\n#[test]\n#[should_panic]\n#[allow(dead_code)]",
        "#[allow(dead_code)] #[wasm_bindgen_test]",
        "#[test] #[cfg(unix)]",
        "#[cfg(unix)] #[tokio::test]",
        "#[test] #[ignore = \"must still count\"]",
    ] {
        let source = format!("{attributes} fn red_case() {{ assert_eq!(super::f(), 1); }}\n");
        assert_eq!(authored::functions(&source).unwrap(), ["red_case"]);
    }
}

#[test]
fn attribute_stack_in_nested_module_excludes_cfg_test_helpers() {
    let source = "#[cfg(unix)] mod nested {\n\
        #[cfg(test)] fn helper() { assert_eq!(super::f(), 1); }\n\
        #[test] #[should_panic] fn red_case() { assert_eq!(super::f(), 1); }\n}\n";
    assert_eq!(authored::functions(source).unwrap(), ["nested::red_case"]);
    let helper = "#[cfg(test)] fn helper() { assert_eq!(super::f(), 1); }";
    assert!(authored::functions(helper).unwrap().is_empty());
}

#[test]
fn duel_green_still_exempts_ignored_and_cfg_gated_tests() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = "crates/x/tests/check.rs";
    write(root, "crates/x/Cargo.toml", "[package]\nname='aoe-x'\n");
    for gated in ["#[cfg(unix)] #[test]", "#[test] #[ignore]"] {
        write(
            root,
            path,
            &format!("#[test] fn plain() {{}}\n{gated} fn gated() {{}}\n"),
        );
        let red = focus::CheckReport {
            build_failed: true,
            ..Default::default()
        };
        let mut green = focus::CheckReport {
            passed: true,
            ..Default::default()
        };
        let error = green::validate(root, &[path.into()], None, &red, &green).unwrap_err();
        assert!(error.contains("check.rs::plain"), "{error}");
        assert!(!error.contains("gated"), "{error}");
        green.tests.push("aoe-x::check$plain".into());
        assert!(green::validate(root, &[path.into()], None, &red, &green).is_ok());
    }
}

#[test]
fn a_duel_commit_formats_the_agent_code_first() {
    let (_temp, root) = fixture("true");
    write(
        &root,
        "Makefile",
        "hooks-check:\n\t@true\nfmt:\n\t@sed -i 's/fn  own/fn own/' src/lib.rs\n",
    );
    write(&root, "src/lib.rs", "fn  own() {}\n");
    run(&root, &["config", "user.email", "duel@example.com"]);
    run(&root, &["config", "user.name", "Duel"]);
    let commit = tree::commit(&root, "1", "implementation", "codex", None).unwrap();
    let committed = git::git(&root, &["show", &format!("{commit}:src/lib.rs")]).unwrap();
    assert_eq!(committed, "fn own() {}");
    assert!(
        tree::changed(&root).unwrap().is_empty(),
        "nothing left behind"
    );
}

#[test]
fn implementer_may_demote_a_production_item_by_adding_its_cfg_test_line_only() {
    let original =
        "pub fn f() {}\npub(super) use apply::apply;\npub(crate) fn due() -> u8 {\n    1\n}\n";
    for (after, allowed) in [
        (
            original.replace("pub(super) use", "#[cfg(test)]\npub(super) use"),
            true,
        ),
        (
            original.replace("pub(crate) fn due", "#[cfg(test)]\npub(crate) fn due"),
            true,
        ),
        (
            original
                .replace("pub(crate) fn due", "#[cfg(test)]\npub(crate) fn due")
                .replace("    1\n", "    2\n"),
            false,
        ),
        (
            format!("{original}#[cfg(test)]\nfn helper() -> u8 {{\n    3\n}}\n"),
            false,
        ),
    ] {
        let (_temp, root) = fixture("true");
        write(&root, "crates/x/src/lib.rs", original);
        run(&root, &["add", "crates/x/src/lib.rs"]);
        run(&root, &["commit", "-qm", "demotion fixture"]);
        let head = git::git(&root, &["rev-parse", "HEAD"]).unwrap();
        write(&root, "crates/x/src/lib.rs", &after);
        let result = tree::validate(&root, false, &head, "feature");
        assert_eq!(result.is_ok(), allowed, "{after}: {result:?}");
    }
}

#[test]
fn implementer_may_merge_split_or_drop_a_test_only_import() {
    let original = "#[cfg(test)]\nuse std::collections::BTreeSet;\nuse std::collections::{BTreeMap, VecDeque};\npub fn f() {}\n#[cfg(test)]\nfn helper() -> u8 {\n    1\n}\n";
    let merged = original.replace(
        "#[cfg(test)]\nuse std::collections::BTreeSet;\nuse std::collections::{BTreeMap, VecDeque};",
        "use std::collections::{BTreeMap, BTreeSet, VecDeque};",
    );
    for (after, allowed) in [
        (merged.clone(), true),
        (
            original.replace("#[cfg(test)]\nuse std::collections::BTreeSet;\n", ""),
            true,
        ),
        (
            original.replace("pub fn f", "#[cfg(test)]\nuse std::fmt::Write;\npub fn f"),
            true,
        ),
        (merged.replace("    1\n", "    2\n"), false),
    ] {
        let (_temp, root) = fixture("true");
        write(&root, "crates/x/src/lib.rs", original);
        run(&root, &["add", "crates/x/src/lib.rs"]);
        run(&root, &["commit", "-qm", "import fixture"]);
        let head = git::git(&root, &["rev-parse", "HEAD"]).unwrap();
        write(&root, "crates/x/src/lib.rs", &after);
        let result = tree::validate(&root, false, &head, "feature");
        assert_eq!(result.is_ok(), allowed, "{after}: {result:?}");
    }
}

#[test]
fn implementer_may_re_record_compat_pins_of_a_version_it_bumps_only() {
    let dir = "crates/x/src/tests/round/compat";
    let lib = "pub const SNAPSHOT_VERSION: u16 = 68;\n";
    for (bump, pins, allowed) in [
        (true, vec!["v69.postcard", "v69.schema"], true),
        (false, vec!["v68.schema"], false),
        (true, vec!["v70.schema"], false),
        (true, vec!["v69.rs"], false),
    ] {
        let (_temp, root) = fixture("true");
        write(&root, "crates/x/src/lib.rs", lib);
        write(&root, &format!("{dir}/v68.schema"), "old\n");
        run(&root, &["add", "crates"]);
        run(&root, &["commit", "-qm", "pin fixture"]);
        let head = git::git(&root, &["rev-parse", "HEAD"]).unwrap();
        if bump {
            write(&root, "crates/x/src/lib.rs", &lib.replace("68", "69"));
            fs::remove_file(root.join(format!("{dir}/v68.schema"))).unwrap();
        }
        for pin in &pins {
            write(&root, &format!("{dir}/{pin}"), "new\n");
        }
        let result = tree::validate(&root, false, &head, "feature");
        assert_eq!(result.is_ok(), allowed, "{pins:?}: {result:?}");
        if bump && allowed {
            std::os::unix::fs::symlink(
                root.join("crates/x/src/lib.rs"),
                root.join(format!("{dir}/v68.json")),
            )
            .unwrap();
            let linked = tree::validate(&root, false, &head, "feature");
            assert!(linked.is_err(), "a symlinked pin passed: {linked:?}");
        }
    }
}

#[test]
fn implementer_may_move_or_repeat_cfg_test_statements_never_drop_one() {
    let original = "fn build() {\n    #[cfg(test)]\n    let seen = Mutex::new(Vec::new());\n    one();\n    #[cfg(test)]\n    frame.check(world);\n}\n";
    let split = "fn build() {\n    pass_a();\n    pass_b();\n}\nfn pass_a() {\n    #[cfg(test)]\n    let seen = Mutex::new(Vec::new());\n    one();\n}\nfn pass_b() {\n    #[cfg(test)]\n    let seen = Mutex::new(Vec::new());\n    #[cfg(test)]\n    frame.check(world);\n}\n";
    let dropped = original.replace("    #[cfg(test)]\n    frame.check(world);\n", "");
    for (after, allowed) in [(split.to_owned(), true), (dropped, false)] {
        let (_temp, root) = fixture("true");
        write(&root, "crates/x/src/lib.rs", original);
        run(&root, &["add", "crates/x/src/lib.rs"]);
        run(&root, &["commit", "-qm", "statement fixture"]);
        let head = git::git(&root, &["rev-parse", "HEAD"]).unwrap();
        write(&root, "crates/x/src/lib.rs", &after);
        write(&root, "crates/x/src/new.rs", "pub fn added() {}\n");
        let result = tree::validate(&root, false, &head, "feature");
        assert_eq!(result.is_ok(), allowed, "{after}: {result:?}");
        if let Err(error) = result {
            let path = error
                .split("its diff is in ")
                .nth(1)
                .and_then(|rest| rest.split(')').next())
                .unwrap_or_else(|| panic!("{error}"));
            let patch = fs::read_to_string(path).unwrap();
            assert!(patch.contains("-    frame.check(world);"), "{patch}");
            assert!(patch.contains("+pub fn added() {}"), "{patch}");
            assert!(!root.join("crates/x/src/new.rs").exists());
        }
    }
}
