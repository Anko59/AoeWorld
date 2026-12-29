//! The pins read the checkout at run time. A light gate runs dev's judge, which was built before
//! the branch: a branch that adds a file with its rule must pass, a file without one must not.
use super::*;
use serde_json::json;
use std::fs;
use tempfile::TempDir;

const REGISTRY: &[u8] = include_bytes!("../../../../../gates/registry.json");
const RULES: &str = include_str!("../../../../../gates/ci-rules.json");
const CI_WORKFLOW: &str = include_str!("../../../../../.github/workflows/ci.yml");
const NIGHTLY_WORKFLOW: &str = include_str!("../../../../../.github/workflows/nightly.yml");
fn put(root: &Path, name: &str, text: impl AsRef<[u8]>) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(root)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// A checkout that passes every pin, with the repository's own registry, rules and workflows.
fn checkout() -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    git(root, &["init", "--quiet", "--template="]);
    put(root, "Cargo.toml", "[workspace]\nmembers = []\n");
    put(root, "gates/registry.json", REGISTRY);
    put(root, "gates/ci-rules.json", RULES);
    put(root, ".github/workflows/ci.yml", CI_WORKFLOW);
    put(root, ".github/workflows/nightly.yml", NIGHTLY_WORKFLOW);
    put(root, "browser/tests/play.spec.ts", "");
    git(root, &["add", "."]);
    temp
}

#[test]
fn a_consistent_checkout_passes_every_pin() {
    let temp = checkout();
    assert_eq!(problems(temp.path()).unwrap(), Vec::<String>::new());
    check(temp.path()).unwrap();
}

/// The rules with one more rule, as a branch writes it beside the file it adds.
fn rules_covering(glob: &str) -> String {
    let mut rules: serde_json::Value = serde_json::from_str(RULES).unwrap();
    rules["paths"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "effect": "docs", "globs": [glob] }));
    rules.to_string()
}

#[test]
fn a_new_file_no_rule_covers_is_refused_and_one_with_its_rule_passes() {
    let temp = checkout();
    let root = temp.path();
    put(root, "newdir/notes.txt", "x");
    git(root, &["add", "newdir/notes.txt"]);
    let error = check(root).unwrap_err().to_string();
    assert!(
        error.contains("no gates/ci-rules.json rule covers these top-level paths: {\"newdir\"}"),
        "{error}"
    );
    // The same data the judge reads from the checkout, edited by the branch: nothing is embedded.
    put(root, "gates/ci-rules.json", rules_covering("newdir/**"));
    git(root, &["add", "gates/ci-rules.json"]);
    check(root).expect("the branch added the rule with the file");
}

#[test]
fn a_file_created_but_not_yet_staged_is_judged_too() {
    let temp = checkout();
    put(temp.path(), "unstaged.txt", "x");
    assert!(check(temp.path()).is_err());
}

#[test]
fn a_crate_of_the_workspace_owns_its_files_without_a_rule() {
    let temp = checkout();
    let root = temp.path();
    put(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/x\"]\n",
    );
    put(root, "crates/x/Cargo.toml", "[package]\nname = \"x\"\n");
    put(root, "crates/x/src/lib.rs", "");
    git(root, &["add", "."]);
    // A crate path is owned by its crate, so no rule has to name it.
    assert_eq!(unruled_paths(root).unwrap(), Vec::<String>::new());
}

#[test]
fn the_workflow_pins_name_what_to_edit() {
    let temp = checkout();
    let root = temp.path();
    put(
        root,
        ".github/workflows/ci.yml",
        CI_WORKFLOW.replace("needs.select.outputs.e2e == 'true'", "true"),
    );
    let error = check(root).unwrap_err().to_string();
    assert!(
        error.contains("job e2e must run when needs.select.outputs.e2e == 'true'"),
        "{error}"
    );
    put(root, ".github/workflows/ci.yml", CI_WORKFLOW);
    put(
        root,
        ".github/workflows/nightly.yml",
        NIGHTLY_WORKFLOW.replace("- run: make deny", "- run: make lint"),
    );
    let error = check(root).unwrap_err().to_string();
    assert!(error.contains("nightly.yml must run make deny"), "{error}");
}
