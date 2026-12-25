use super::super::super::tests::{Scripted, run_for, worse};
use super::super::super::{BasePlayed, BranchPlayed, Run, Runner, execute, home};
use super::*;
use crate::game_score::pr::fixtures::{spread, standard};
use serde_json::json;
use std::cell::Cell;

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

const KEY: &str = "0123456789abcdef0123456789abcdef";

fn entry(key: &str, revision: &str) -> String {
    json!({
        "key": key, "revision": revision, "stored_at": 1, "workers": [1, 4],
        "build_seconds": 100.0, "play_seconds": 200.0, "report": standard()
    })
    .to_string()
}

/// GitHub with one artifact of `dev` for `KEY`; its download writes `file`, or fails without one.
fn github(file: Option<String>) -> impl Fn(&[&str]) -> Result<String, BoxError> {
    move |arguments| {
        if arguments[0] == "api" {
            return Ok(listing(&[(&artifact_name(KEY), false, 30, "dev")]));
        }
        assert_eq!(arguments[..3], ["run", "download", "30"]);
        let text = file.as_ref().ok_or("the download failed")?;
        fs::write(Path::new(arguments.last().unwrap()).join(FILE), text)?;
        Ok(String::new())
    }
}

#[test]
fn the_entry_of_the_very_commit_is_taken_and_one_of_another_commit_is_not() {
    let results = tempfile::tempdir().expect("results");
    let base = "b".repeat(40);
    let other = github(Some(entry(KEY, &"c".repeat(40))));
    let asked = (KEY, Some(base.as_str()));
    let error = fetch(&other, "o/r", asked, results.path()).expect_err("another commit");
    assert!(error.to_string().contains("was made from cccc"), "{error}");
    assert!(cache::load(results.path(), KEY).is_none());

    let own = github(Some(entry(KEY, &base)));
    assert!(fetch(&own, "o/r", asked, results.path()).expect("its own"));
    assert_eq!(cache::load(results.path(), KEY).unwrap().revision, base);

    let anywhere = tempfile::tempdir().expect("results");
    assert!(fetch(&other, "o/r", (KEY, None), anywhere.path()).expect("the first look"));
}

#[test]
fn a_failed_a_partial_and_a_mistaken_download_leave_nothing_in_the_cache() {
    let base = "b".repeat(40);
    let whole = entry(KEY, &base);
    let files = [
        None,
        Some(String::new()),
        Some(whole[..whole.len() / 2].to_owned()),
        Some(entry(
            &KEY.replace("0123456789abcdef0", "0123456789abcdeff"),
            &base,
        )),
    ];
    for file in files {
        let results = tempfile::tempdir().expect("results");
        let gh = github(file.clone());
        let found = fetch(&gh, "o/r", (KEY, Some(base.as_str())), results.path());
        assert!(found.is_err(), "{file:?}");
        assert_eq!(fs::read_dir(results.path()).unwrap().count(), 0, "{file:?}");
    }
    let results = tempfile::tempdir().expect("results");
    let empty = |_: &[&str]| Ok(listing(&[]));
    assert!(!fetch(&empty, "o/r", (KEY, Some(base.as_str())), results.path()).expect("none"));
}

/// A runner whose second look downloads `file` from `github`.
struct Looking {
    first: Scripted,
    file: Option<String>,
    looks: Cell<usize>,
}

impl Runner for Looking {
    fn play_branch(&self, run: &Run) -> Result<BranchPlayed, BoxError> {
        assert_eq!(
            self.looks.get(),
            0,
            "the look comes after the branch's games"
        );
        self.first.play_branch(run)
    }

    fn look_again(&self, run: &Run, base: &str, key: &str) -> bool {
        self.looks.set(self.looks.get() + 1);
        let results = home::results(&run.home);
        let gh = github(self.file.clone());
        fetch(&gh, "o/r", (key, Some(base)), &results).unwrap_or(false)
    }

    fn play_base(&self, run: &Run, scenarios: &[String]) -> Result<BasePlayed, BoxError> {
        self.first.play_base(run, scenarios)
    }
}

/// How often the merge base was looked for and played, and what the terminal says.
fn second_look(file: Option<String>) -> (usize, usize, String) {
    let home = tempfile::tempdir().expect("home");
    let runner = Looking {
        first: Scripted::new(worse(), standard()),
        file,
        looks: Cell::new(0),
    };
    let mut run = run_for(home.path());
    run.base_key = Some(KEY.to_owned());
    let outcome = execute(&run, &runner, &spread(1.0)).expect("outcome");
    assert_eq!(
        outcome.regressions[0].number, "arrived",
        "compared all the same"
    );
    let played = runner.first.base_calls.get();
    (runner.looks.get(), played, outcome.terminal)
}

#[test]
fn numbers_dev_left_while_the_branch_played_spare_the_merge_bases_build() {
    let (looks, played, terminal) = second_look(Some(entry(KEY, &"b".repeat(40))));
    assert_eq!((looks, played), (1, 0));
    assert!(terminal.contains("merge base: cache hit"), "{terminal}");
}

#[test]
fn a_second_look_that_brings_nothing_usable_builds_the_merge_base() {
    let whole = entry(KEY, &"b".repeat(40));
    for file in [
        None,
        Some(whole[..whole.len() / 2].to_owned()),
        Some(entry(KEY, &"c".repeat(40))),
    ] {
        let (looks, played, terminal) = second_look(file);
        assert_eq!((looks, played), (1, 1));
        assert!(terminal.contains("merge base: cache miss"), "{terminal}");
    }
}
