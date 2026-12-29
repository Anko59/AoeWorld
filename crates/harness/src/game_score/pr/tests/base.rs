use super::*;

fn git(directory: &Path, args: &[&str]) -> String {
    super::git(directory, args).unwrap_or_else(|error| panic!("{error}"))
}

fn commit(repo: &Path, text: &str) -> String {
    fs::write(repo.join("game.txt"), text).expect("file");
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", text]);
    git(repo, &["rev-parse", "HEAD"])
}

/// A repository of two commits, `target/` ignored, and an empty home.
fn fixture() -> (tempfile::TempDir, tempfile::TempDir, String, String) {
    let repo = tempfile::tempdir().expect("repository");
    git(repo.path(), &["init", "-q"]);
    git(
        repo.path(),
        &["config", "user.email", "fixture@example.invalid"],
    );
    git(repo.path(), &["config", "user.name", "Fixture"]);
    git(repo.path(), &["config", "commit.gpgsign", "false"]);
    fs::write(repo.path().join(".gitignore"), "target/\n").expect("ignore");
    let first = commit(repo.path(), "one");
    let second = commit(repo.path(), "two");
    (repo, tempfile::tempdir().expect("home"), first, second)
}

fn text(checkout: &Path) -> String {
    fs::read_to_string(checkout.join("game.txt")).expect("game.txt")
}

#[test]
fn jobs_use_separate_revisions_and_remove_only_their_own_worktrees() {
    let (repo, home, first, second) = fixture();
    let old = home.path().join("base");
    fs::create_dir(&old).unwrap();
    fs::write(old.join("game.txt"), "keep").unwrap();
    let before = git(repo.path(), &["worktree", "list", "--porcelain"]);
    let a = Checkout::new(repo.path(), home.path(), &first).unwrap();
    let b = Checkout::new(repo.path(), home.path(), &second).unwrap();
    assert_eq!(git(a.path(), &["rev-parse", "HEAD"]), first);
    assert!(super::git(a.path(), &["symbolic-ref", "-q", "HEAD"]).is_err());
    assert_eq!(text(a.path()), "one");
    assert_eq!(text(b.path()), "two");
    fs::write(a.path().join("game.txt"), "local change").unwrap();
    let dir = a.path().to_owned();
    drop(a);
    assert!(!dir.exists());
    assert_eq!(text(b.path()), "two");
    drop(b);
    assert!(Checkout::new(repo.path(), home.path(), "unknown").is_err());
    assert_eq!(
        git(repo.path(), &["worktree", "list", "--porcelain"]),
        before
    );
    assert_eq!(text(&old), "keep");
    assert_eq!(text(repo.path()), "two");
}
