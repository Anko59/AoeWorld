use super::*;
use crate::ship::tests::run;
use std::fs;

fn repo(before: &str) -> (tempfile::TempDir, String) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("crates/x/src/tests")).unwrap();
    fs::write(root.join("crates/x/src/tests/mod.rs"), before).unwrap();
    run(root, &["init", "-q", "-b", "task"]);
    run(root, &["add", "--all"]);
    run(root, &["commit", "-q", "-m", "base"]);
    (temp, "HEAD".into())
}

const PATH: &str = "crates/x/src/tests/mod.rs";
const OLD: &str = "#[test]\nfn grows() {\n    let w = world();\n    assert_eq!(w.food(), 10);\n    assert!(w.alive());\n}\n#[test]\nfn shrinks() {\n    let w = world();\n    assert_eq!(\n        w.food(),\n        10\n    );\n}\n";

fn write(root: &Path, text: &str) {
    fs::write(root.join(PATH), text).unwrap();
}

#[test]
fn assertions_are_compared_without_whitespace_and_a_changed_value_is_another_assertion() {
    let a = assertions(
        "assert_eq!(\n  w.food(),\n  10\n);\nlet x = 1;\nassert!(w.alive());\nexpect(page.title()).toBe('a b');\n",
    );
    assert!(a.contains("assert_eq!(w.food(),10)"), "{a:?}");
    assert!(a.contains("assert!(w.alive())"), "{a:?}");
    assert!(a.contains("expect(page.title()).toBe('ab')"), "{a:?}");
    assert_eq!(a.len(), 3);
    assert!(!assertions("assert_eq!(w.food(), 11);").is_subset(&a));
    assert!(assertions("let v = r.expect(\"x\");").is_empty());
    // Non-ASCII text outside an assertion is skipped, not sliced.
    let wide = assertions("let s = \"a \u{2014} b\"; assert_eq!(s, \"\u{e9}\");");
    assert_eq!(wide.len(), 1, "{wide:?}");
}

#[test]
fn extending_an_existing_test_is_fine_and_loosening_it_is_not() {
    let (temp, base) = repo(OLD);
    let root = temp.path();
    let paths = vec![PATH.to_owned()];
    write(
        root,
        &OLD.replace(
            "assert!(w.alive());",
            "assert!(w.alive());\n    assert_eq!(w.mills(), 2);",
        ),
    );
    assert_eq!(
        check(root, &base, &paths, false).unwrap(),
        Vec::<String>::new()
    );
    write(
        root,
        &OLD.replace("assert_eq!(w.food(), 10);", "assert_eq!(w.food(), 9);"),
    );
    let error = check(root, &base, &paths, false).unwrap_err();
    assert!(
        error.contains("grows lost or changed the assertion `assert_eq!(w.food(),10)`"),
        "{error}"
    );
    write(root, &OLD.replace("    assert!(w.alive());\n", ""));
    assert!(
        check(root, &base, &paths, true)
            .unwrap_err()
            .contains("grows lost")
    );
}

#[test]
fn a_fold_needs_every_assertion_to_survive_and_only_the_trim_may_fold() {
    let (temp, base) = repo(OLD);
    let root = temp.path();
    let paths = vec![PATH.to_owned()];
    // `shrinks` is folded into `grows`, whose body already holds its assertion.
    write(
        root,
        "#[test]\nfn grows() {\n    let w = world();\n    assert_eq!(w.food(), 10);\n    assert!(w.alive());\n}\n",
    );
    let folds = check(root, &base, &paths, true).unwrap();
    assert_eq!(folds, vec![format!("{PATH}::shrinks -> {PATH}::grows")]);
    let error = check(root, &base, &paths, false).unwrap_err();
    assert!(error.contains("shrinks was removed"), "{error}");
    // Removing a test whose assertion lives nowhere else is refused even in the trim.
    write(
        root,
        "#[test]\nfn grows() {\n    assert!(w.alive());\n    assert_eq!(w.food(), 10);\n}\n#[test]\nfn other() {\n    assert_eq!(w.gold(), 1);\n}\n",
    );
    let (temp, base) = repo(
        "#[test]\nfn lone() {\n    assert_eq!(w.gold(), 3);\n}\n#[test]\nfn keep() {\n    assert!(true);\n}\n",
    );
    write(temp.path(), "#[test]\nfn keep() {\n    assert!(true);\n}\n");
    let error = check(temp.path(), &base, &paths, true).unwrap_err();
    assert!(
        error.contains("lone was removed and not every assertion"),
        "{error}"
    );
}

#[test]
fn a_task_names_the_tests_it_replaces_and_only_those_may_lose_assertions() {
    let task = "Task: contact becomes a wake.\n- Replaces: `grows`, `formation::tests::waiting::old_rule`\nTest: `new_rule`.\n";
    let replaced = replaced(task);
    assert_eq!(
        replaced.iter().cloned().collect::<Vec<_>>(),
        vec![
            "formation::tests::waiting::old_rule".to_owned(),
            "grows".to_owned()
        ]
    );
    let waiting = "crates/simulation/src/game_world/formation/tests/waiting.rs";
    assert!(is_replaced(&replaced, waiting, "old_rule"));
    assert!(!is_replaced(
        &replaced,
        "crates/x/src/tests/other.rs",
        "old_rule"
    ));
    assert!(is_replaced(&replaced, "crates/x/src/anywhere.rs", "grows"));
    let (temp, base) = repo(OLD);
    let root = temp.path();
    let paths = vec![PATH.to_owned()];
    let named = super::replaced(task);
    write(
        root,
        &OLD.replace(
            "assert_eq!(w.food(), 10);\n    assert!",
            "assert_eq!(w.food(), 0);\n    assert!",
        ),
    );
    assert!(check_replacing(root, &base, &paths, false, &named).is_ok());
    assert!(
        check(root, &base, &paths, false).is_err(),
        "unnamed: refused"
    );
    write(root, &OLD.replace("10\n    );", "0\n    );"));
    let error = check_replacing(root, &base, &paths, false, &named).unwrap_err();
    assert!(error.contains("shrinks"), "{error}");
    write(root, &OLD[OLD.find("#[test]\nfn shrinks").unwrap()..]);
    assert!(
        check_replacing(root, &base, &paths, false, &named).is_ok(),
        "a replaced test may go"
    );
}
