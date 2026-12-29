//! Fixtures mutate ONLY their own tempfile repositories.
use super::*;
mod batch;
mod index_context;
mod metadata;
mod witness;

fn run(root: &Path, args: &[&str]) -> Vec<u8> {
    git(root, args, None).expect("Git fixture command")
}

fn put(root: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    relative(name).unwrap();
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn repo() -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    run(root, &["init", "--quiet", "--template="]);
    run(root, &["config", "user.name", "Fixture"]);
    run(root, &["config", "user.email", "fixture@example.invalid"]);
    run(root, &["config", "commit.gpgsign", "false"]);
    put(root, "code.rs", "pub fn original() {}\n");
    put(root, "Cargo.lock", "# original lock bytes\n");
    put(root, "fuzz/Cargo.lock", "# fuzz lock bytes\n");
    put(root, "fuzz/fuzz_targets/example.rs", "fn main() {}\n");
    put(
        root,
        ".gitignore",
        "/reports/\n/local-assets/\n/.cache/\n/target/\n",
    );
    run(root, &["add", "."]);
    run(root, &["commit", "--quiet", "-m", "base"]);
    temp
}

fn index_bytes(root: &Path) -> Vec<u8> {
    let path = line(run(
        root,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    ))
    .unwrap();
    fs::read(path).unwrap()
}

#[test]
fn partial_staging_checks_invalid_index_not_valid_worktree() {
    let repo = repo();
    let root = repo.path();
    put(root, "code.rs", "invalid rust\n".repeat(501));
    run(root, &["add", "code.rs"]);
    put(root, "code.rs", "pub fn valid_working_only() {}\n");
    let before = index_bytes(root);
    let refs_before = run(root, &["for-each-ref", "--format=%(refname) %(objectname)"]);
    let head_before = fs::read(root.join(".git/HEAD")).unwrap();
    let snapshot = Snapshot::prepare(root, Kind::Index).unwrap();
    assert_ne!(snapshot.root(), root);
    assert!(!snapshot.identity.clean_commit);
    assert!(snapshot.identity.isolated_inputs);
    assert_eq!(snapshot.paths, ["code.rs"]);
    // Actual canonical structure gate rejects index bytes despite valid worktree.
    let error = snapshot
        .run_checked(|checkout| {
            crate::policy::structure(checkout).map_err(|error| Box::new(error) as Box<dyn Error>)
        })
        .unwrap_err();
    assert!(error.to_string().contains("501 lines (max 500)"));
    // A typed Clippy runner must receive this same checkout, not source root.
    snapshot
        .run_checked(|checkout| {
            assert!(syn::parse_file(&fs::read_to_string(checkout.join("code.rs"))?).is_err());
            Ok(())
        })
        .unwrap();
    assert_eq!(before, index_bytes(root));
    assert_eq!(
        refs_before,
        run(root, &["for-each-ref", "--format=%(refname) %(objectname)"])
    );
    assert_eq!(head_before, fs::read(root.join(".git/HEAD")).unwrap());
    assert!(
        fs::read_to_string(root.join("code.rs"))
            .unwrap()
            .contains("valid_working_only")
    );
}

#[test]
fn staged_rename_and_deletion_use_both_names_and_never_resurrect_worktree_file() {
    let repo = repo();
    let root = repo.path();
    run(root, &["mv", "code.rs", "renamed snow ☃.rs"]);
    run(root, &["rm", "fuzz/fuzz_targets/example.rs"]);
    put(root, "code.rs", "old path restored only in worktree\n");
    put(
        root,
        "fuzz/fuzz_targets/example.rs",
        "deleted path restored only in worktree\n",
    );
    let snapshot = Snapshot::prepare(root, Kind::Index).unwrap();
    assert_eq!(
        snapshot.paths,
        [
            "code.rs",
            "fuzz/fuzz_targets/example.rs",
            "renamed snow ☃.rs"
        ]
    );
    assert!(!snapshot.root().join("code.rs").exists());
    assert!(
        !snapshot
            .root()
            .join("fuzz/fuzz_targets/example.rs")
            .exists()
    );
    assert_eq!(
        fs::read(snapshot.root().join("renamed snow ☃.rs")).unwrap(),
        b"pub fn original() {}\n"
    );
}

#[test]
fn candidate_attributes_and_source_configuration_cannot_convert_exported_bytes() {
    let repo = repo();
    let root = repo.path();
    put(
        root,
        ".gitattributes",
        "code.rs text eol=crlf ident filter=untrusted\n",
    );
    run(root, &["add", ".gitattributes"]);
    // No shell/filter is needed in this test. Private repo must not inherit this.
    run(root, &["config", "core.autocrlf", "true"]);
    let before = index_bytes(root);
    let config = fs::read(root.join(".git/config")).unwrap();
    let snapshot = Snapshot::prepare(root, Kind::Index).unwrap();
    assert_eq!(
        fs::read(snapshot.root().join("code.rs")).unwrap(),
        b"pub fn original() {}\n"
    );
    assert_eq!(config, fs::read(root.join(".git/config")).unwrap());
    assert_eq!(before, index_bytes(root));
}

#[test]
fn changed_index_and_snapshot_mutations_invalidate_even_failed_gate_results() {
    let repo = repo();
    let root = repo.path();
    let snapshot = Snapshot::prepare(root, Kind::Index).unwrap();
    put(root, "code.rs", "pub fn changed() {}\n");
    run(root, &["add", "code.rs"]);
    assert!(snapshot.verify_source().is_err());
    let snapshot = Snapshot::prepare(root, Kind::Index).unwrap();
    let error = snapshot
        .run_checked::<()>(|checkout| {
            put(checkout, "code.rs", "pub fn gate_mutation() {}\n");
            Err("original gate failure".into())
        })
        .unwrap_err();
    assert!(error.to_string().contains("export altered code.rs"));
}

#[test]
fn linked_worktree_index_is_used_not_main_index_and_both_remain_byte_identical() {
    let main = repo();
    let owner = tempfile::tempdir().unwrap();
    let linked = owner.path().join("linked");
    run(
        main.path(),
        &[
            "worktree",
            "add",
            "--quiet",
            "--detach",
            linked.to_str().unwrap(),
            "HEAD",
        ],
    );
    // All metadata changes above belong to the fixture. Snapshot creates none.
    put(&linked, "code.rs", "pub fn linked_index() {}\n");
    run(&linked, &["add", "code.rs"]);
    put(&linked, "code.rs", "pub fn linked_working_only() {}\n");
    let main_before = index_bytes(main.path());
    let linked_before = index_bytes(&linked);
    let snapshot = Snapshot::prepare(&linked, Kind::Index).unwrap();
    assert_eq!(
        fs::read(snapshot.root().join("code.rs")).unwrap(),
        b"pub fn linked_index() {}\n"
    );
    snapshot.run_checked(|_| Ok(())).unwrap();
    assert_eq!(main_before, index_bytes(main.path()));
    assert_eq!(linked_before, index_bytes(&linked));
    // TempDir cleanup owns both fixture roots; no computed repository deletion.
}

#[test]
fn intent_to_add_and_unsafe_paths_fail_closed() {
    let repo = repo();
    put(repo.path(), "intent.rs", "pub fn pending() {}\n");
    run(repo.path(), &["add", "-N", "intent.rs"]);
    assert!(
        Snapshot::prepare(repo.path(), Kind::Index)
            .unwrap_err_text()
            .contains("intent-to-add")
    );
    for path in [
        "../escape",
        "/absolute",
        "a/../../escape",
        ".git/config",
        "a/.GIT/config",
        "a\\b",
        "C:evil",
        "a//b",
    ] {
        assert!(relative(path).is_err(), "{path}");
    }
}

#[cfg(unix)]
#[test]
fn symlink_is_rejected_before_any_export_or_candidate_target_read() {
    let repo = repo();
    std::os::unix::fs::symlink("../../outside", repo.path().join("candidate-link")).unwrap();
    run(repo.path(), &["add", "candidate-link"]);
    let before = index_bytes(repo.path());
    assert!(
        Snapshot::prepare(repo.path(), Kind::Index)
            .unwrap_err_text()
            .contains("no symlinks/gitlinks")
    );
    assert_eq!(before, index_bytes(repo.path()));
}

// Result::unwrap_err requires Snapshot: Debug (TempDir ownership is not evidence).
trait ErrorText {
    fn unwrap_err_text(self) -> String;
}
impl ErrorText for Result<Snapshot> {
    fn unwrap_err_text(self) -> String {
        match self {
            Ok(_) => panic!("expected rejected scope"),
            Err(error) => error.to_string(),
        }
    }
}
