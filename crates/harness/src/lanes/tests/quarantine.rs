use crate::lanes::quarantine::{self, added, entries};
use serde_json::{Value, json};
use std::path::Path;

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        / 86_400;
    crate::ci_report::calendar::iso(days * 86_400)[..10].to_owned()
}

fn entry(test: &str, issue: &str, added_on: &str) -> Value {
    json!({"test": test, "gate": "test-e2e", "issue": issue, "added": added_on, "reason": "flaky on CI"})
}

/// A checkout whose merge base holds `before` and whose head holds `after`.
fn repo(before: &Value, after: &Value) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "--quiet", "-b", "dev"]);
    std::fs::create_dir_all(root.join("gates")).unwrap();
    std::fs::write(root.join("gates/flaky.json"), before.to_string()).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    std::fs::write(root.join("gates/flaky.json"), after.to_string()).unwrap();
    git(root, &["commit", "--quiet", "-am", "quarantine"]);
    (dir, base)
}

fn issue(state: &'static str, body: &'static str) -> impl Fn(&[&str]) -> quarantine::Result<Value> {
    move |args: &[&str]| {
        assert_eq!(&args[..2], ["issue", "view"]);
        Ok(json!({"state": state, "body": body}))
    }
}

#[test]
fn an_entry_counts_as_added_unless_the_base_holds_it_exactly() {
    let before = entries(&json!([entry("a.spec.ts:1", "#1", "2026-12-01")]).to_string()).unwrap();
    let now = entries(
        &json!([
            entry("a.spec.ts:1", "#1", "2026-12-01"),
            entry("b.spec.ts:2", "#2", "2026-12-01")
        ])
        .to_string(),
    )
    .unwrap();
    let new = added(&before, &now);
    assert_eq!(new.len(), 1);
    assert_eq!(new[0]["test"], "b.spec.ts:2");
    // Re-dated or re-pointed: changed, so checked as new.
    let redated = entries(&json!([entry("a.spec.ts:1", "#1", "2026-12-07")]).to_string()).unwrap();
    assert_eq!(added(&before, &redated).len(), 1);
    let repointed =
        entries(&json!([entry("a.spec.ts:1", "#9", "2026-12-01")]).to_string()).unwrap();
    assert_eq!(added(&before, &repointed).len(), 1);
}

#[test]
fn a_re_pointed_entry_needs_an_open_flaky_issue_too() {
    let (dir, base) = repo(
        &json!([entry("tests/e2e/a.spec.ts:12", "#1200", &today())]),
        &json!([entry("tests/e2e/a.spec.ts:12", "#5", &today())]),
    );
    assert!(
        quarantine::check(dir.path(), &issue("CLOSED", "<!-- flaky: a > t -->"), &base).is_err()
    );
    let checked =
        quarantine::check(dir.path(), &issue("OPEN", "<!-- flaky: a > t -->"), &base).unwrap();
    assert!(checked.contains("1 added or changed"), "{checked}");
}

#[test]
fn a_new_quarantine_naming_an_open_flaky_issue_holds() {
    let (dir, base) = repo(
        &json!([]),
        &json!([entry("tests/e2e/a.spec.ts:12", "#1200", &today())]),
    );
    let checked =
        quarantine::check(dir.path(), &issue("OPEN", "<!-- flaky: a > t -->"), &base).unwrap();
    assert!(checked.contains("1 added or changed"), "{checked}");
}

#[test]
fn a_closed_or_unlabelled_issue_or_an_invalid_list_does_not_hold() {
    let (dir, base) = repo(
        &json!([]),
        &json!([entry("tests/e2e/a.spec.ts:12", "#1200", &today())]),
    );
    assert!(
        quarantine::check(dir.path(), &issue("CLOSED", "<!-- flaky: a > t -->"), &base).is_err()
    );
    assert!(quarantine::check(dir.path(), &issue("OPEN", "area:simulation"), &base).is_err());
    // Older than 14 days: the quarantine gate refuses it, so the rule does too.
    let (dir, base) = repo(
        &json!([]),
        &json!([entry("tests/e2e/a.spec.ts:12", "#1200", "2026-01-01")]),
    );
    let error =
        quarantine::check(dir.path(), &issue("OPEN", "<!-- flaky: a > t -->"), &base).unwrap_err();
    assert!(error.contains("not a valid quarantine"), "{error}");
}

#[test]
fn ending_a_quarantine_holds_without_reading_any_issue() {
    let (dir, base) = repo(
        &json!([entry("tests/e2e/a.spec.ts:12", "#1200", &today())]),
        &json!([]),
    );
    let never = |_: &[&str]| -> quarantine::Result<Value> { Err("no issue is read".into()) };
    let checked = quarantine::check(dir.path(), &never, &base).unwrap();
    assert!(
        checked.contains("0 added") && checked.contains("1 removed"),
        "{checked}"
    );
}

#[test]
fn a_report_marked_flaky_in_its_body_counts_by_the_marker_alone() {
    let (dir, base) = repo(
        &json!([]),
        &json!([entry("tests/e2e/a.spec.ts:12", "#1200", &today())]),
    );
    let marked = |args: &[&str]| {
        assert_eq!(&args[..2], ["issue", "view"]);
        Ok(json!({"state": "OPEN", "body": "x\n\n<!-- flaky: a.spec > t -->"}))
    };
    assert!(quarantine::check(dir.path(), &marked, &base).is_ok());
    assert!(quarantine::check(dir.path(), &issue("OPEN", "no marker"), &base).is_err());
}
