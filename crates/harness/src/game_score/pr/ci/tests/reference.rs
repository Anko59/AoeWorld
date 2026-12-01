use super::*;
use serde_json::json;

fn listing(items: &[(&str, bool, u64, &str)]) -> String {
    let artifacts: Vec<_> = items
        .iter()
        .map(|(name, expired, run, branch)| {
            json!({
                "name": name, "expired": expired,
                "workflow_run": {
                    "id": run, "head_branch": branch,
                    "repository_id": 77, "head_repository_id": 77
                }
            })
        })
        .collect();
    json!({"total_count": artifacts.len(), "artifacts": artifacts}).to_string()
}

#[test]
fn the_name_holds_the_first_sixteen_digits_of_the_key() {
    let key = "0123456789abcdef".to_owned() + &"f".repeat(48);
    assert_eq!(artifact_name(&key), "game-score-0123456789abcdef");
    assert_eq!(artifact_name("abc"), "game-score-abc");
}

#[test]
fn the_newest_run_of_dev_that_has_the_artifact_is_the_reference() {
    let name = "game-score-0123456789abcdef";
    let text = listing(&[
        (name, false, 30, "dev"),
        (name, false, 20, "dev"),
        (name, false, 10, "dev"),
    ]);
    assert_eq!(dev_run(&text, name).expect("listing"), Some(30));
}

#[test]
fn an_artifact_of_a_pull_request_an_expired_one_and_another_name_are_not_references() {
    let name = "game-score-0123456789abcdef";
    let text = listing(&[
        (name, false, 40, "harness/some-branch"),
        (name, true, 30, "dev"),
        ("game-score-ffffffffffffffff", false, 25, "dev"),
        ("performance-report", false, 22, "dev"),
        (name, false, 20, "dev"),
    ]);
    assert_eq!(dev_run(&text, name).expect("listing"), Some(20));
    let none = listing(&[(name, false, 40, "feature"), (name, true, 30, "dev")]);
    assert_eq!(dev_run(&none, name).expect("listing"), None);
    assert_eq!(dev_run(&listing(&[]), name).expect("empty"), None);
}

#[test]
fn an_artifact_without_its_run_is_skipped_and_a_broken_listing_is_an_error() {
    let name = "game-score-0123456789abcdef";
    let text = json!({"artifacts": [
        {"name": name, "expired": false, "workflow_run": null},
        {"name": name, "expired": false, "workflow_run": {
            "id": 9, "head_branch": "dev", "repository_id": 77, "head_repository_id": 77
        }}
    ]})
    .to_string();
    assert_eq!(dev_run(&text, name).expect("listing"), Some(9));
    assert!(dev_run("{", name).is_err());
}

#[test]
fn a_fork_with_a_branch_named_dev_is_not_the_repositorys_dev() {
    let name = "game-score-0123456789abcdef";
    let text = json!({"artifacts": [
        {"name": name, "expired": false, "workflow_run": {
            "id": 50, "head_branch": "dev", "repository_id": 77, "head_repository_id": 4321
        }},
        {"name": name, "expired": false, "workflow_run": {"id": 40, "head_branch": "dev"}},
        {"name": name, "expired": false, "workflow_run": {
            "id": 30, "head_branch": "dev", "repository_id": 77, "head_repository_id": 77
        }}
    ]})
    .to_string();
    assert_eq!(dev_run(&text, name).expect("listing"), Some(30));
}

#[test]
fn the_history_is_every_reference_entry_of_dev() {
    let text = listing(&[
        ("game-score-aaaa", false, 5, "dev"),
        ("game-score-bbbb", true, 4, "dev"),
        ("game-score-cccc", false, 3, "feature"),
        ("game-stage-early", false, 2, "dev"),
    ]);
    assert_eq!(
        dev_names(&text).unwrap(),
        [("game-score-aaaa".to_owned(), 5)]
    );
}
