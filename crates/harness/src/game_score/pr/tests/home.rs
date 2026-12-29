use super::*;

#[test]
fn a_named_home_wins() {
    assert_eq!(
        in_directory(Some(OsString::from("/elsewhere")), Path::new("/repo/.git")),
        Path::new("/elsewhere")
    );
}

#[test]
fn a_worktree_and_its_main_checkout_share_one_home() {
    let repository = tempfile::tempdir().expect("repository");
    let git = |directory: &Path, args: &[&str]| {
        let output = std::process::Command::new("git")
            .current_dir(directory)
            .args(args)
            .output()
            .expect("git");
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(repository.path(), &["init", "-q"]);
    git(
        repository.path(),
        &["config", "user.email", "fixture@example.invalid"],
    );
    git(repository.path(), &["config", "user.name", "Fixture"]);
    git(repository.path(), &["config", "commit.gpgsign", "false"]);
    git(
        repository.path(),
        &["commit", "-q", "--allow-empty", "-m", "one"],
    );
    let linked = repository.path().join("linked");
    git(
        repository.path(),
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            &linked.to_string_lossy(),
        ],
    );
    let main = crate::hooks::common_directory(repository.path()).expect("main");
    let from_linked = crate::hooks::common_directory(&linked).expect("linked");
    assert_eq!(
        std::fs::canonicalize(&main).expect("main"),
        std::fs::canonicalize(&from_linked).expect("linked")
    );
    assert_eq!(
        in_directory(None, &from_linked)
            .file_name()
            .and_then(|n| n.to_str()),
        Some("aoe-game-score")
    );
}
