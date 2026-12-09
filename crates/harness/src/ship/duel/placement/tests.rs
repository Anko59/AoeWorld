use super::*;
use crate::ship::tests::run;

fn write(root: &Path, path: &str, text: &str) {
    fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
    fs::write(root.join(path), text).unwrap();
}

fn repo() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write(root, "crates/x/Cargo.toml", "[package]\nname='aoe-x'\n");
    write(root, "crates/x/src/lib.rs", "mod world;\n");
    write(
        root,
        "crates/x/src/world/mod.rs",
        "#[cfg(test)]\nmod tests;\n",
    );
    write(
        root,
        "crates/x/src/world/tests/mod.rs",
        "mod fixture;\nmod farms;\n",
    );
    write(
        root,
        "crates/x/src/world/tests/fixture.rs",
        "pub fn world() {}\n",
    );
    write(
        root,
        "crates/x/src/world/tests/farms.rs",
        "use super::fixture::world;\nuse crate::elsewhere::thing;\n#[test]\nfn a() {}\n",
    );
    write(
        root,
        "crates/x/src/world/tests.rs",
        "mod tests_dir_marker;\n",
    );
    write(root, "crates/x/tests/api.rs", "#[test]\nfn api() {}\n");
    write(
        root,
        "browser/tests/camera/zoom.spec.ts",
        "import { scene } from './fixtures/scene';\n",
    );
    run(root, &["init", "-q", "-b", "dev"]);
    run(root, &["add", "--all"]);
    run(root, &["commit", "-q", "-m", "x"]);
    temp
}

fn tracked(root: &Path) -> BTreeSet<String> {
    git::git_raw(root, &["ls-files", "-z"])
        .unwrap()
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_guide_lists_the_existing_test_modules_and_the_helpers_they_use() {
    let temp = repo();
    let guide = guide(
        temp.path(),
        "Farms refill. Touches `crates/x/src/world/mod.rs` and crates/nowhere/src/a.rs.",
    );
    assert!(guide.contains("`crates/x/src/world/tests.rs`"), "{guide}");
    assert!(guide.contains("`crates/x/src/world/tests`"), "{guide}");
    assert!(
        guide.contains("helper module `crates/x/src/world/tests/fixture.rs`"),
        "{guide}"
    );
    assert!(guide.contains("`use super::fixture::world;`"), "{guide}");
    assert!(!guide.contains("crate::elsewhere"), "{guide}");
    assert!(
        guide.contains("Add a helper only when none fits"),
        "{guide}"
    );
    assert!(!guide.contains("nowhere"), "{guide}");
    let none = super::guide(temp.path(), "No path here.");
    assert!(none.contains("names no production path"), "{none}");
}

#[test]
fn a_new_test_file_must_sit_in_a_declared_existing_test_module() {
    let temp = repo();
    let root = temp.path();
    let files = tracked(root);
    let ok = |p: &str| refusal(root, &files, p);
    // Declared by the existing tests/mod.rs once the tester adds the line.
    write(
        root,
        "crates/x/src/world/tests/mod.rs",
        "mod fixture;\nmod farms;\nmod mills;\n",
    );
    write(root, "crates/x/src/world/tests/mills.rs", "");
    assert_eq!(ok("crates/x/src/world/tests/mills.rs"), None);
    // Not declared: it never compiles.
    write(root, "crates/x/src/world/tests/orphan.rs", "");
    let why = ok("crates/x/src/world/tests/orphan.rs").unwrap();
    assert!(
        why.contains("no module declares it") && why.contains("crates/x/src/world/tests"),
        "{why}"
    );
    // A commented-out declaration does not count.
    write(
        root,
        "crates/x/src/world/tests/mod.rs",
        "mod fixture;\nmod farms;\n// mod ghost;\n",
    );
    write(root, "crates/x/src/world/tests/ghost.rs", "");
    assert!(ok("crates/x/src/world/tests/ghost.rs").is_some());
    // A cargo integration test is discovered, not declared.
    assert_eq!(ok("crates/x/tests/more.rs"), None);
    // A new top-level test directory in a crate without one.
    write(root, "crates/x/src/extra_tests/mod.rs", "");
    let why = ok("crates/x/src/extra_tests/mod.rs").unwrap();
    assert!(
        why.contains("declare") || why.contains("new test directory"),
        "{why}"
    );
    // A new directory outside any test module.
    write(root, "crates/x/src/world/brand/new/tests.rs", "");
    let why = ok("crates/x/src/world/brand/new/tests.rs").unwrap();
    assert!(why.contains("new test directory outside"), "{why}");
    // A new subdirectory of an existing tests/ is fine when declared along the chain.
    write(
        root,
        "crates/x/src/world/tests/mod.rs",
        "mod fixture;\nmod farms;\nmod area;\n",
    );
    write(root, "crates/x/src/world/tests/area/mod.rs", "mod walls;\n");
    write(root, "crates/x/src/world/tests/area/walls.rs", "");
    assert_eq!(ok("crates/x/src/world/tests/area/mod.rs"), None);
    assert_eq!(ok("crates/x/src/world/tests/area/walls.rs"), None);
}

#[test]
fn a_new_spec_goes_in_an_existing_spec_directory() {
    let temp = repo();
    let files = tracked(temp.path());
    assert_eq!(
        refusal(temp.path(), &files, "browser/tests/camera/pan.spec.ts"),
        None
    );
    let why = refusal(temp.path(), &files, "browser/tests/fresh/pan.spec.ts").unwrap();
    assert!(
        why.contains("no browser spec area exists at `browser/tests/fresh`"),
        "{why}"
    );
    let why = refusal(
        temp.path(),
        &files,
        "crates/x/src/world/tests/newdata/seed.json",
    )
    .unwrap();
    assert!(why.contains("new directory"), "{why}");
}

#[test]
fn validate_checks_only_added_files_against_the_round_start() {
    let temp = repo();
    let root = temp.path();
    let head = git::git(root, &["rev-parse", "HEAD"]).unwrap();
    write(root, "crates/x/src/world/tests/farms.rs", "// edited\n");
    write(root, "crates/x/src/world/tests/stray.rs", "");
    let paths = vec![
        "crates/x/src/world/tests/farms.rs".to_owned(),
        "crates/x/src/world/tests/stray.rs".to_owned(),
    ];
    let error = validate(root, &head, &paths).unwrap_err();
    assert!(
        error.contains("stray.rs") && !error.contains("farms.rs"),
        "{error}"
    );
    assert!(validate(root, &head, &paths[..1]).is_ok());
}
