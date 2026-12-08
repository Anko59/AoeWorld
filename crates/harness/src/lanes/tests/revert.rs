use crate::lanes::{revert, start};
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
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A repository: `green` (last green run), then the culprit `pr`, then `later` on dev.
struct Repo {
    dir: tempfile::TempDir,
    green: String,
    pr: String,
    later: String,
}

fn repo() -> Repo {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "--quiet", "-b", "dev"]);
    std::fs::write(root.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(root.join("b.txt"), "b\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", "base"]);
    let green = git(root, &["rev-parse", "HEAD"]);
    std::fs::write(root.join("a.txt"), "one\nTWO\nthree\n").unwrap();
    git(root, &["commit", "--quiet", "-am", "the culprit (#7)"]);
    let pr = git(root, &["rev-parse", "HEAD"]);
    std::fs::write(root.join("b.txt"), "b\nmore\n").unwrap();
    git(root, &["commit", "--quiet", "-am", "later (#8)"]);
    let later = git(root, &["rev-parse", "HEAD"]);
    Repo {
        dir,
        green,
        pr,
        later,
    }
}

fn runs(list: &[(&str, &str, &str)]) -> Value {
    let runs: Vec<Value> = list
        .iter()
        .map(|(event, conclusion, sha)| json!({"event": event, "conclusion": conclusion, "head_sha": sha}))
        .collect();
    json!({ "workflow_runs": runs })
}

#[test]
fn only_a_revert_branch_names_a_pull_request() {
    assert_eq!(revert::number("revert/1363"), Some(1363));
    for branch in [
        "revert/x",
        "revert/0",
        "fix/1363",
        "revert/",
        "exp/revert/1",
    ] {
        assert_eq!(revert::number(branch), None, "{branch}");
    }
}

#[test]
fn dev_is_red_when_its_latest_finished_run_failed_and_green_is_the_last_success() {
    let state = revert::dev_state(&runs(&[
        ("push", "cancelled", "c"),
        ("push", "failure", "b"),
        ("pull_request", "success", "x"),
        ("schedule", "success", "a"),
    ]));
    assert_eq!(state, (Some("a".to_owned()), true));
    let state = revert::dev_state(&runs(&[("push", "success", "b"), ("push", "failure", "a")]));
    assert_eq!(state, (Some("b".to_owned()), false));
}

#[test]
fn a_merge_commit_is_read_only_from_a_pull_request_merged_into_dev() {
    let merged = |_: &[&str]| {
        Ok(
            json!({"state": "MERGED", "baseRefName": "dev", "title": "T", "mergeCommit": {"oid": "abc"}}),
        )
    };
    assert_eq!(
        revert::merge_commit(&merged, 7).unwrap(),
        ("abc".to_owned(), "T".to_owned())
    );
    let open = |_: &[&str]| Ok(json!({"state": "OPEN", "baseRefName": "dev"}));
    assert!(revert::merge_commit(&open, 7).is_err());
    let main = |_: &[&str]| {
        Ok(json!({"state": "MERGED", "baseRefName": "main", "mergeCommit": {"oid": "abc"}}))
    };
    assert!(revert::merge_commit(&main, 7).is_err());
}

#[test]
fn the_inverse_must_be_exact_even_after_later_merges() {
    let repo = repo();
    let root = repo.dir.path();
    git(root, &["switch", "--quiet", "-c", "revert/7", &repo.later]);
    git(root, &["revert", "--no-edit", &repo.pr]);
    let head = git(root, &["rev-parse", "HEAD"]);
    assert!(revert::exact_inverse(root, &repo.later, &head, &repo.pr).unwrap());
    // One more line anywhere: not the revert lane.
    std::fs::write(root.join("b.txt"), "b\nmore\nextra\n").unwrap();
    git(root, &["commit", "--quiet", "-am", "extra"]);
    let head = git(root, &["rev-parse", "HEAD"]);
    assert!(!revert::exact_inverse(root, &repo.later, &head, &repo.pr).unwrap());
    // An empty change is never a revert.
    assert!(!revert::exact_inverse(root, &repo.later, &repo.later, &repo.pr).unwrap());
}

#[test]
fn the_culprit_landed_after_the_last_green_run_of_a_red_dev() {
    let repo = repo();
    let root = repo.dir.path();
    let answer = |list: Vec<(&'static str, &'static str, String)>| {
        let value = json!({"workflow_runs": list.iter().map(|(e, c, s)| json!({"event": e, "conclusion": c, "head_sha": s})).collect::<Vec<_>>()});
        move |_: &[&str]| Ok(value.clone())
    };
    let red = answer(vec![
        ("push", "failure", repo.later.clone()),
        ("push", "success", repo.green.clone()),
    ]);
    let why = revert::culprit(root, &red, "o/r", &repo.pr).unwrap();
    assert!(why.contains("dev is red"), "{why}");
    let green_after = answer(vec![
        ("push", "failure", repo.later.clone()),
        ("push", "success", repo.pr.clone()),
    ]);
    assert!(
        revert::culprit(root, &green_after, "o/r", &repo.pr)
            .unwrap_err()
            .contains("before the last green")
    );
    let green_now = answer(vec![("push", "success", repo.later.clone())]);
    assert!(
        revert::culprit(root, &green_now, "o/r", &repo.pr)
            .unwrap_err()
            .contains("not red")
    );
}

#[test]
fn the_revert_commit_and_description_name_the_pull_request() {
    let message = start::message(
        7,
        "the culprit",
        "abc",
        "dev is red since the last green run at 123",
    );
    assert!(message.starts_with("Revert \"the culprit\" (#7)\n\n"));
    assert!(message.trim_end().ends_with("Reverts: #7"));
    let body = start::description(7, "dev is red");
    assert!(body.starts_with("<!-- level: high -->\n## Why\n"));
    assert!(body.contains("## What\n") && body.contains("## For AI\n"));
}

#[test]
fn the_whole_rule_holds_only_for_an_exact_revert_branch_of_a_red_dev() {
    let repo = repo();
    let root = repo.dir.path();
    git(root, &["switch", "--quiet", "-c", "revert/7", &repo.later]);
    git(root, &["revert", "--no-edit", &repo.pr]);
    let head = git(root, &["rev-parse", "HEAD"]);
    let (pr, later, green) = (repo.pr.clone(), repo.later.clone(), repo.green.clone());
    let api = move |args: &[&str]| -> revert::Result<Value> {
        Ok(if args[0] == "pr" {
            assert_eq!(args[2], "7");
            json!({"state": "MERGED", "baseRefName": "dev", "title": "T", "mergeCommit": {"oid": pr}})
        } else {
            runs(&[
                ("push", "failure", later.as_str()),
                ("push", "success", green.as_str()),
            ])
        })
    };
    let checked = revert::check(root, &api, "o/r", "revert/7", &repo.later, &head).unwrap();
    assert!(checked.starts_with("exact revert of #7 ("), "{checked}");
    assert!(checked.contains("dev is red"), "{checked}");
    // Another branch name, or another number, is not this rule.
    assert!(revert::check(root, &api, "o/r", "fix/7", &repo.later, &head).is_err());
    // A green dev: no rule, whatever the diff.
    let pr = repo.pr.clone();
    let later = repo.later.clone();
    let green_now = move |args: &[&str]| -> revert::Result<Value> {
        Ok(if args[0] == "pr" {
            json!({"state": "MERGED", "baseRefName": "dev", "title": "T", "mergeCommit": {"oid": pr}})
        } else {
            runs(&[("push", "success", later.as_str())])
        })
    };
    assert!(
        revert::check(root, &green_now, "o/r", "revert/7", &repo.later, &head)
            .unwrap_err()
            .contains("not red")
    );
}
