use super::*;
use crate::ship::tests::run;
use std::fs;

#[test]
fn only_tests_the_plan_names_are_protected_from_the_trim() {
    let task = "Title\n\n- [ ] Farms (S) · Test: refilled_farm_keeps_food fails now\n- [ ] Mills (S) · Test: none yet\n";
    assert_eq!(
        plan_tests(task),
        vec![
            "- [ ] Farms (S) · Test: refilled_farm_keeps_food fails now".to_owned(),
            "- [ ] Mills (S) · Test: none yet".to_owned()
        ]
    );
    let added = [
        "crates/x/src/tests.rs::refilled_farm_keeps_food".to_owned(),
        "crates/x/src/tests.rs::refilled_farm_twice".to_owned(),
    ];
    let named = named_by_plan(task, &added);
    assert_eq!(named.len(), 1);
    assert!(named.contains(&added[0]));
}

#[test]
fn added_tests_count_names_and_net_lines_against_the_duel_base() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("crates/x/src/tests")).unwrap();
    fs::write(
        root.join("crates/x/src/tests/old.rs"),
        "#[test]\nfn before() {}\n",
    )
    .unwrap();
    run(root, &["init", "-q", "-b", "dev"]);
    run(root, &["add", "--all"]);
    run(root, &["commit", "-q", "-m", "base"]);
    let base = git::git(root, &["rev-parse", "HEAD"]).unwrap();
    fs::write(
        root.join("crates/x/src/tests/old.rs"),
        "#[test]\nfn before() {}\n#[test]\nfn one() {}\n#[test]\nfn two() {}\n",
    )
    .unwrap();
    run(root, &["add", "--all"]);
    run(root, &["commit", "-q", "-m", "tests"]);
    let (names, lines) = added(root, &base).unwrap();
    assert_eq!(
        names,
        vec![
            "crates/x/src/tests/old.rs::one".to_owned(),
            "crates/x/src/tests/old.rs::two".to_owned()
        ]
    );
    assert_eq!(lines, 4);
    // A trim that removes an added test and keeps the old one nets fewer lines.
    fs::write(
        root.join("crates/x/src/tests/old.rs"),
        "#[test]\nfn before() {}\n#[test]\nfn one() {}\n",
    )
    .unwrap();
    let (names, lines) = added(root, &base).unwrap();
    assert_eq!((names.len(), lines), (1, 2));
}

#[test]
fn a_trim_may_delete_tests_this_duel_added_but_never_an_earlier_one() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("crates/x/src/tests")).unwrap();
    let file = root.join("crates/x/src/tests/mod.rs");
    fs::write(&file, "#[test]\nfn before() {}\n").unwrap();
    run(root, &["init", "-q", "-b", "task"]);
    run(root, &["add", "--all"]);
    run(root, &["commit", "-q", "-m", "base"]);
    let base = git::git(root, &["rev-parse", "HEAD"]).unwrap();
    fs::write(
        &file,
        "#[test]\nfn before() {}\n#[test]\nfn one() {}\n#[test]\nfn two() {}\n",
    )
    .unwrap();
    run(root, &["add", "--all"]);
    run(root, &["commit", "-q", "-m", "duel"]);
    let head = git::git(root, &["rev-parse", "HEAD"]).unwrap();
    fs::write(&file, "#[test]\nfn before() {}\n#[test]\nfn one() {}\n").unwrap();
    let paths = tree::validate_trim(root, &head, "task", &base, &Default::default()).unwrap();
    assert_eq!(paths, vec!["crates/x/src/tests/mod.rs".to_owned()]);
    // The earlier test goes: the trim is refused and its edit discarded.
    fs::write(&file, "#[test]\nfn one() {}\n#[test]\nfn two() {}\n").unwrap();
    let error = tree::validate_trim(root, &head, "task", &base, &Default::default()).unwrap_err();
    assert!(
        error.contains("::before") && error.contains("restored"),
        "{error}"
    );
    assert!(fs::read_to_string(&file).unwrap().contains("fn two"));
    // Unless the Task's `Replaces:` line names it.
    fs::write(&file, "#[test]\nfn one() {}\n#[test]\nfn two() {}\n").unwrap();
    let replaced = super::folds::replaced("Replaces: `tests::before`\n");
    assert!(tree::validate_trim(root, &head, "task", &base, &replaced).is_ok());
}

#[test]
fn the_fold_trailer_reaches_the_commit_message_between_the_phase_and_the_author() {
    let mut message = tree::message("Title\n\nbody", "test-trim", "codex", Some("m"));
    let at = message.rfind("\nCo-Authored-By").unwrap();
    message.insert_str(at, "\nDuel-Fold: a::x -> a::y");
    assert!(message.starts_with("Trim tests: Title"));
    assert!(
        message
            .contains("Harness-Phase: test-trim\nDuel-Fold: a::x -> a::y\nCo-Authored-By: codex")
    );
}

#[test]
fn a_trim_cannot_gut_a_test_the_duel_added() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("crates/x/src/tests")).unwrap();
    let file = root.join("crates/x/src/tests/mod.rs");
    fs::write(
        &file,
        "#[test]\nfn base_one() {\n    assert_eq!(a(), 1);\n}\n",
    )
    .unwrap();
    run(root, &["init", "-q", "-b", "task"]);
    run(root, &["add", "--all"]);
    run(root, &["commit", "-q", "-m", "base"]);
    fs::write(&file, "#[test]\nfn base_one() {\n    assert_eq!(a(), 1);\n}\n#[test]\nfn refill_keeps_food() {\n    assert_eq!(food(), 10);\n}\n").unwrap();
    run(root, &["add", "--all"]);
    run(root, &["commit", "-q", "-m", "duel"]);
    let paths = vec!["crates/x/src/tests/mod.rs".to_owned()];
    fs::write(&file, "#[test]\nfn base_one() {\n    assert_eq!(a(), 1);\n}\n#[test]\nfn refill_keeps_food() {\n    assert!(true);\n}\n").unwrap();
    let error = folds::check(root, "HEAD", &paths, true).unwrap_err();
    assert!(
        error.contains("refill_keeps_food lost or changed"),
        "{error}"
    );
}
