//! Exercise the real publisher with a private checkout and offline GitHub and reviewer.
use super::{command, git};
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn only_the_reviewed_remote_head_gets_auto_merge_and_a_success_status() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("checkout");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-q", "-b", "feature", "--template="]);
    fs::create_dir(root.join("gates")).unwrap();
    fs::write(
        root.join("gates/registry.json"),
        include_str!("../../../../gates/registry.json"),
    )
    .unwrap();
    git(&root, &["add", "gates"]);
    git(&root, &["commit", "-m", "base"]);
    git(&root, &["update-ref", "refs/remotes/origin/dev", "HEAD"]);
    git(&root, &["commit", "--allow-empty", "-m", "change"]);
    let head = git(&root, &["rev-parse", "HEAD"]);
    let stub = |name: &str, script: &str| {
        let p = dir.path().join(name);
        fs::write(&p, format!("#!/bin/sh\nset -eu\n{script}")).unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
    };
    stub(
        "git",
        r#"
case "$*" in
  *"remote get-url origin") echo https://github.com/project/test ;;
  *"fetch --quiet origin dev") ;;
  push*) echo "$*" >> ../log ; echo "pre-commit phase fmt: 1.250s" >&2 ;;
  *) PATH="$OLD_PATH" exec git "$@" ;;
esac"#,
    );
    fs::write(dir.path().join("clip.webm"), b"fixture").unwrap();
    stub(
        "make",
        r#"
[ "$2" = video-probe ]
printf '%s\n' 'Input #0' 'Duration: 00:00:02.00, start: 0' 'Stream #0: Video: VP9' 'Stream #1: Audio: Opus'
"#,
    );
    // Codex prints the plain answer, Claude wraps it. Only the blocked run asks Claude.
    stub(
        "claude",
        r#"
[ "$AOE_AGENT_ROLE" = reviewer ]
[ "$MODE" = blocked ]
echo review >> ../log
case "$*" in
  *"Another reviewer"*) finding= ruling='{\"id\":1,\"stands\":true,\"evidence\":\"read\"}' ;;
  *) finding='{\"severity\":\"major\",\"detail\":\"Blocking defect\",\"test_integrity\":false}' ruling= ;;
esac
printf '%s\n' '{"result":"{\"grade\":4,\"summary\":\"Read\",\"findings\":['"$finding"'],\"rulings\":['"$ruling"']}"}'"#,
    );
    stub(
        "codex",
        r#"
[ "$AOE_AGENT_ROLE" = reviewer ]
[ "$MODE" != blocked ]
echo review >> ../log
ruling=
case "$*" in *"Blocking defect"*) ruling='{"id":1,"stands":false,"evidence":"fixed"}' ;; esac
printf '%s\n' '{"grade":9,"summary":"Checked the diff.","findings":[{"severity":"minor","detail":"Suggestion","test_integrity":false}],"rulings":['"$ruling"']}'"#,
    );
    stub(
        "gh",
        r#"
echo "$*" >> ../log
case "$*" in
   *"--attach"*) echo "read:project required" >&2; exit 1 ;;
   *"--state merged"*|*"--paginate"*) echo '[]'; exit ;;
   *"body=@"*) for arg do case "$arg" in body=@*) cat "${arg#body=@}" >> ../log ;; esac; done ;;
esac
if [ "$1 $2" = "pr list" ]; then
  printf '[{"id":"id","number":1,"url":"https://github.com/project/test/pull/1","baseRefName":"dev","headRefOid":"%s","isDraft":true}]' "$REMOTE"
fi"#,
    );
    fs::write(
        dir.path().join("body"),
        "<!-- level: high -->\n## Why\n#12\n## What\nTest\n## For AI\nRefs #12\nCloses #42",
    )
    .unwrap();
    let publish = |remote: &str, mode: &str| {
        let path = std::env::var("PATH").unwrap();
        let out = command(env!("CARGO_BIN_EXE_aoe-harness"))
            .current_dir(&root)
            .arg("ship")
            .env("OLD_PATH", &path)
            .env("PATH", format!("{}:{path}", dir.path().display()))
            .env("REMOTE", remote)
            .env("SHIP_TITLE", "Change")
            .env("SHIP_BODY", "../body")
            .env_remove("AOE_AGENT_ROLE")
            .env("SHIP_VIDEO", dir.path().join("clip.webm"))
            .env("MODE", mode)
            .env("SHIP_ISSUE", "12")
            .env("SHIP_MODEL", "test-model")
            .env(
                "SHIP_REVIEWER",
                if mode == "blocked" { "claude" } else { "" },
            )
            .env_remove("SHIP_FORCE")
            .env("SHIP_DRAFT", if mode == "draft" { "1" } else { "0" })
            .env("CI", "1")
            .output()
            .unwrap();
        let log = dir.path().join("log");
        let calls = fs::read_to_string(&log).unwrap_or_default();
        let _ = fs::remove_file(log);
        (out, calls)
    };
    let (out, calls) = publish(&head, "publish");
    assert!(!out.status.success() && !calls.contains("push origin"));
    assert!(
        command(env!("CARGO_BIN_EXE_aoe-harness"))
            .current_dir(&root)
            .arg("hooks-install")
            .env("CI", "1")
            .status()
            .unwrap()
            .success()
    );
    let (out, calls) = publish(&head, "blocked");
    assert!(
        !out.status.success()
            && String::from_utf8_lossy(&out.stderr).contains("independent review did not pass"),
        "{out:?}"
    );
    assert!(
        !calls.contains("push origin")
            && !calls.contains("harness/review")
            && !calls.contains("AutoMerge")
    );
    let (out, _) = publish(&head, "publish");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("commit the fixes first"),
        "{out:?}"
    );
    // The fixture has no Makefile for the commit hook, so the next commit is written directly.
    let fix = ["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "fix"];
    let head = git(&root, &fix);
    git(&root, &["update-ref", "HEAD", &head]);
    let (out, calls) = publish(&head, "draft");
    assert!(
        out.status.success() && calls.contains("push origin"),
        "{out:?}"
    );
    assert!(!calls.contains("harness/review") && !calls.contains("AutoMerge"));
    let (out, calls) = publish("changed", "publish");
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("remote head changed"),
        "{out:?}"
    );
    assert!(!calls.contains("harness/review") && !calls.contains("AutoMerge"));
    let (out, calls) = publish(&head, "publish");
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("read:project required"));
    assert!(!calls.contains("![Showcase]"));
    for label in [
        "For humans",
        "1.250s",
        "For AI",
        "aoe-delivery",
        "review_yield",
        "Unverified suggestions",
        "Agent-Model: test-model",
        "Issue: #42",
    ] {
        assert!(calls.contains(label), "missing {label} in {calls}");
    }
    assert!(!calls.contains("Closes #12"));
    let mut remaining = calls.as_str();
    for step in [
        "review",
        &format!("push origin {head}:refs/heads/feature"),
        "context=harness/review",
        "state=pending",
        "pr ready",
        "enablePullRequestAutoMerge",
        "expectedHeadOid:$head",
        &format!("head={head}"),
        "state=success",
    ] {
        remaining = remaining
            .split_once(step)
            .unwrap_or_else(|| panic!("missing {step} in {calls}"))
            .1;
    }
}
