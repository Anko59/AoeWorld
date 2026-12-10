//! What keeps an experiment's files and branch out of the product ([`guard`]).
use crate::planning::experiment::guard;

#[test]
fn recordings_saves_and_large_binaries_stay_out_and_ship_refuses_an_experiment_branch() {
    let entries = [
        ("src/a.rs".to_owned(), false, 90_000),
        ("evidence/run.mp4".to_owned(), true, 10),
        ("saves/asia.save".to_owned(), true, 5),
        ("data/big.json".to_owned(), false, 2 << 20),
        ("img/shot.png".to_owned(), true, 200 << 10),
        ("img/icon.png".to_owned(), true, 2 << 10),
    ];
    let said = guard::refused(&entries).join("\n");
    for hit in ["run.mp4", "asia.save", "big.json", "shot.png"] {
        assert!(said.contains(hit), "{hit}\n{said}");
    }
    assert!(
        !said.contains("a.rs") && !said.contains("icon.png"),
        "{said}"
    );
    assert!(
        guard::refuse_ship("exp/7-culling")
            .unwrap_err()
            .contains("make report")
    );
    assert!(guard::refuse_ship("task/7-x").is_ok());
}

#[test]
fn an_adopted_task_must_bring_a_test_file() {
    assert_eq!(guard::named("experiment #7"), Some(7));
    assert_eq!(guard::named("experiment #7 adopted"), Some(7));
    assert_eq!(guard::named("a one-line fix"), None);
    for path in [
        "crates/a/tests/x.rs",
        "crates/a/src/tests.rs",
        "web/a.test.ts",
        "b/foo_test.rs",
    ] {
        assert!(guard::is_test(path), "{path}");
    }
    let none = ["crates/a/src/lib.rs".to_owned()];
    assert!(
        guard::require_test(7, &none)
            .unwrap_err()
            .contains("at least one test file")
    );
    let some = [
        "crates/a/src/lib.rs".to_owned(),
        "crates/a/src/tests.rs".to_owned(),
    ];
    assert_eq!(
        guard::require_test(7, &some).unwrap(),
        ["crates/a/src/tests.rs"]
    );
}

#[test]
fn the_branch_diff_lists_added_files_with_their_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    git(&["init", "-q"]);
    std::fs::write(dir.path().join("a.txt"), "a").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    let base = git(&["rev-parse", "HEAD"]);
    std::fs::write(dir.path().join("b.rs"), "fn b() {}\n").unwrap();
    std::fs::write(dir.path().join("c.bin"), [0u8, 1, 2, 0, 0]).unwrap();
    std::fs::remove_file(dir.path().join("a.txt")).unwrap();
    std::fs::write(dir.path().join("run.mp4"), "frames").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "work"]);
    std::fs::remove_file(dir.path().join("run.mp4")).unwrap();
    git(&["commit", "-qam", "drop the recording"]);
    let mut found = guard::entries(dir.path(), &base).unwrap();
    found.sort();
    // Binary is judged only where it decides (64 KiB to 1 MiB); a deleted recording still counts.
    assert_eq!(
        found,
        [
            ("b.rs".to_owned(), false, 10),
            ("c.bin".to_owned(), false, 5),
            ("run.mp4".to_owned(), false, 6)
        ]
    );
    let refused = guard::check_history(dir.path(), &base).unwrap_err();
    assert!(
        refused.contains("run.mp4") && refused.contains("rewrite the branch"),
        "{refused}"
    );
}
