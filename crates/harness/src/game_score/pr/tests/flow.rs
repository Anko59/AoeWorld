//! Scripted runner tests for played games, cached entries and their outcomes.
use super::*;
use crate::game_score::pr::fixtures::{MAP, diverging, set, spread, standard};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::fs;

pub(super) struct Scripted {
    pub(super) branch: RefCell<Option<Value>>,
    pub(super) crash: Option<String>,
    pub(super) base: Result<Value, String>,
    pub(super) branch_calls: Cell<usize>,
    pub(super) base_calls: Cell<usize>,
}

impl Scripted {
    pub(super) fn new(branch: Value, base: Value) -> Self {
        Self {
            branch: RefCell::new(Some(branch)),
            crash: None,
            base: Ok(base),
            branch_calls: Cell::new(0),
            base_calls: Cell::new(0),
        }
    }
}

impl Runner for Scripted {
    fn play_branch(&self, _: &Run) -> Result<BranchPlayed, BoxError> {
        self.branch_calls.set(self.branch_calls.get() + 1);
        Ok(BranchPlayed {
            report: self.branch.borrow().clone(),
            crash: self.crash.clone(),
        })
    }

    fn play_base(&self, _: &Run) -> Result<Value, BoxError> {
        self.base_calls.set(self.base_calls.get() + 1);
        match &self.base {
            Ok(report) => Ok(report.clone()),
            Err(why) => Err(why.clone().into()),
        }
    }
}

pub(super) fn run_for(home: &Path) -> Run {
    Run {
        root: PathBuf::from("/repo"),
        home: home.to_owned(),
        head: "a".repeat(40),
        base: Some("b".repeat(40)),
        map_hash: MAP.to_owned(),
        package_directory: PathBuf::from("/packages"),
        branch_key: "branch-key".to_owned(),
        base_key: Some("base-key".to_owned()),
        dirty: false,
        run_link: None,
        notes: Vec::new(),
        stage: ci::staged::Staged {
            scenario: "stage-late".into(),
            directory: "/stages".into(),
            map_hash: MAP.into(),
            list_hash: "list".into(),
            asked: false,
            named: false,
        },
    }
}

pub(super) fn worse() -> Value {
    let mut branch = standard();
    set(
        &mut branch,
        "late",
        "late",
        "service.arrival.marches_arrived_permille",
        json!(900),
    );
    branch
}

pub(super) fn stored(home: &Path, key: &str) -> Option<cache::Entry> {
    cache::load(&home::results(home), key)
}

#[test]
fn a_miss_plays_both_sides_stores_both_entries_and_compares() {
    let home = tempfile::tempdir().expect("home");
    let runner = Scripted::new(worse(), standard());
    let outcome = execute(&run_for(home.path()), &runner, &spread(1.0)).expect("outcome");
    assert!(outcome.ran);
    assert_eq!((runner.branch_calls.get(), runner.base_calls.get()), (1, 1));
    assert_eq!(
        stored(home.path(), "branch-key").map(|e| e.revision),
        Some("a".repeat(40))
    );
    let base = stored(home.path(), "base-key").expect("the merge base is kept");
    assert_eq!(base.revision, "b".repeat(40));
    assert!(outcome.section.starts_with("### Real-map games"));
    assert!(
        outcome
            .section
            .contains("| late/late | share of marches arrived |")
    );
    assert!(
        outcome
            .section
            .contains("merge base: cache miss, played bbbbbbbbbbbb")
    );
    assert_eq!(outcome.head, "a".repeat(40));
    assert_eq!(outcome.base, Some("b".repeat(40)));
    assert!(
        outcome
            .summary
            .contains("different game: 1 numbers moved, 1 beyond their usual spread (1 worse)"),
        "{}",
        outcome.summary
    );
    assert!(
        outcome
            .section
            .contains("**different game**: 1 numbers moved, 1 beyond their usual spread"),
        "the first lines say which case it is"
    );
    assert_eq!(outcome.regressions[0].number, "arrived");
    assert!(outcome.drops().contains("late/late arrived -"));
    assert!(Outcome::default().drops().is_empty());
    assert_eq!(
        outcome.fault, None,
        "a moved key row is reported separately"
    );
}

#[test]
fn the_same_game_is_said_in_the_summary_and_in_the_first_line() {
    let home = tempfile::tempdir().expect("home");
    let runner = Scripted::new(standard(), standard());
    let outcome = execute(&run_for(home.path()), &runner, &spread(1.0)).expect("outcome");
    assert!(
        outcome
            .summary
            .starts_with("informational: same game as the merge base ("),
        "{}",
        outcome.summary
    );
    assert!(
        outcome
            .section
            .contains("- **same game**: every number of every compared window")
    );
}

#[test]
fn a_hit_for_the_merge_base_plays_only_the_branch() {
    let home = tempfile::tempdir().expect("home");
    let first = Scripted::new(standard(), standard());
    execute(&run_for(home.path()), &first, &spread(1.0)).expect("first");
    // Another commit of the branch (new game code), the same merge base.
    let mut next = run_for(home.path());
    next.branch_key = "other-branch-key".to_owned();
    let second = Scripted::new(worse(), standard());
    let outcome = execute(&next, &second, &spread(1.0)).expect("second");
    assert_eq!((second.branch_calls.get(), second.base_calls.get()), (1, 0));
    assert!(
        outcome.section.contains("merge base: cache hit ("),
        "{}",
        outcome.section
    );
    assert!(
        outcome
            .section
            .contains("(entry base-key, made from bbbbbbbbbbbb)")
    );
    assert!(
        outcome
            .section
            .contains("| late/late | share of marches arrived |")
    );
}

#[test]
fn a_game_state_already_played_is_not_played_again() {
    let home = tempfile::tempdir().expect("home");
    let run = run_for(home.path());
    let first = Scripted::new(worse(), standard());
    let a = execute(&run, &first, &spread(1.0)).expect("first");
    let second = Scripted::new(standard(), standard());
    let b = execute(&run, &second, &spread(1.0)).expect("second");
    assert_eq!((second.branch_calls.get(), second.base_calls.get()), (0, 0));
    assert!(
        b.section.contains("this branch: cache hit ("),
        "{}",
        b.section
    );
    assert_eq!(a.summary, b.summary, "the same numbers, said the same way");
}

#[test]
fn a_working_tree_that_differs_from_head_is_played_every_time_and_not_stored() {
    let home = tempfile::tempdir().expect("home");
    let mut run = run_for(home.path());
    run.dirty = true;
    let runner = Scripted::new(worse(), standard());
    let outcome = execute(&run, &runner, &spread(1.0)).expect("first");
    let again = Scripted::new(worse(), standard());
    execute(&run, &again, &spread(1.0)).expect("second");
    assert_eq!(again.branch_calls.get(), 1, "never a hit");
    assert!(stored(home.path(), "branch-key").is_none());
    assert!(
        stored(home.path(), "base-key").is_some(),
        "the merge base is still the merge base"
    );
    assert!(outcome.section.contains(
        "note: the working tree differs from HEAD in the game's inputs: this result is not stored"
    ));
}

#[test]
fn runs_that_differ_between_worker_counts_are_reported_and_never_stored() {
    let home = tempfile::tempdir().expect("home");
    let runner = Scripted::new(diverging(standard()), standard());
    let outcome = execute(&run_for(home.path()), &runner, &spread(1.0)).expect("outcome");
    assert!(outcome.ran);
    assert!(
        outcome
            .section
            .contains("determinism: natural DIFFERENT GAMES"),
        "{}",
        outcome.section
    );
    assert!(stored(home.path(), "branch-key").is_none());
    assert!(outcome.summary.contains("different games"));
}

#[test]
fn a_branch_that_crashed_is_a_verdict_and_the_merge_base_is_left_alone() {
    let home = tempfile::tempdir().expect("home");
    let mut runner = Scripted::new(Value::Null, standard());
    runner.branch = RefCell::new(None);
    runner.crash = Some("the release build of this branch failed: boom".to_owned());
    let outcome = execute(&run_for(home.path()), &runner, &spread(1.0)).expect("outcome");
    assert!(outcome.ran);
    assert_eq!(runner.base_calls.get(), 0);
    assert!(
        outcome
            .section
            .contains("crash: the release build of this branch failed: boom")
    );
    assert!(outcome.summary.contains("crashed"), "{}", outcome.summary);
    assert!(stored(home.path(), "branch-key").is_none());
}

#[test]
fn a_merge_base_that_cannot_be_played_leaves_the_branchs_numbers_and_one_line() {
    let home = tempfile::tempdir().expect("home");
    let mut runner = Scripted::new(worse(), standard());
    runner.base = Err("its release build failed: error[E0432]".to_owned());
    let outcome = execute(&run_for(home.path()), &runner, &spread(1.0)).expect("outcome");
    assert!(outcome.ran);
    assert!(
        outcome.section.contains("merge base: not available (the merge base bbbbbbbbbbbb could not be played: its release build failed: error[E0432])"),
        "{}",
        outcome.section
    );
    assert!(
        outcome
            .section
            .contains("Not compared (no numbers for the merge base)")
    );
    assert!(
        outcome
            .summary
            .starts_with("informational: branch numbers only"),
        "{}",
        outcome.summary
    );
    assert!(
        stored(home.path(), "base-key").is_none(),
        "nothing to remember"
    );
    assert!(
        stored(home.path(), "branch-key").is_some(),
        "the branch's numbers still are"
    );
}

#[test]
fn the_merge_base_is_found_against_a_branch_of_origin() {
    let repository = tempfile::tempdir().expect("repository");
    let root = repository.path();
    for args in [
        &["init", "-q"][..],
        &["config", "user.email", "fixture@example.invalid"],
        &["config", "user.name", "Fixture"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "--allow-empty", "-m", "dev"],
    ] {
        git(root, args).expect("git");
    }
    let dev = git(root, &["rev-parse", "HEAD"]).expect("dev");
    git(root, &["update-ref", "refs/remotes/origin/dev", &dev]).expect("ref");
    git(root, &["commit", "-q", "--allow-empty", "-m", "branch"]).expect("branch");
    assert_eq!(merge_base(root, "origin/dev").expect("base"), dev);
    git(root, &["tag", "origin/dev"]).expect("a tag that looks like the ref");
    assert_eq!(
        merge_base(root, "origin/dev").expect("base"),
        dev,
        "a tag cannot shadow it"
    );
    assert!(merge_base(root, "origin/missing").is_err());
}

#[test]
fn a_stored_map_of_another_package_schema_is_unavailable_not_a_crash() {
    let dir = tempfile::tempdir().expect("dir");
    let package = dir.path().join("map.json");
    let current = aoe_map::MAP_SCHEMA_VERSION;
    fs::write(
        &package,
        format!(r#"{{"schema_version":{},"tiles":[]}}"#, current - 1),
    )
    .unwrap();
    let why = stale_schema(&package).expect("an older schema is stale");
    assert!(why.contains(&format!("schema {}", current - 1)), "{why}");
    assert!(why.contains("make benchmark-pool"), "{why}");
    fs::write(
        &package,
        format!(r#"{{"schema_version":{current},"tiles":[]}}"#),
    )
    .unwrap();
    assert_eq!(stale_schema(&package), None);
    assert_eq!(stale_schema(&dir.path().join("missing.json")), None);
}

#[test]
fn the_stage_artifact_keeps_every_row_and_the_time_to_play_even_after_a_cache_hit() {
    let home = tempfile::tempdir().expect("home");
    let run = run_for(home.path());
    let mut branch = standard();
    branch["build_seconds"] = json!(17);
    branch["play_seconds"] = json!(208);
    let runner = Scripted::new(branch, standard());
    let first = execute(&run, &runner, &spread(1.0)).unwrap();
    let data = serde_json::to_string(&first).unwrap();
    let artifact: Outcome = serde_json::from_str(&data).unwrap();
    assert_eq!(artifact.section, first.section);
    for line in [
        "**Verdict**",
        "**Every row**",
        "**How long it took**",
        "built in 17.0 s, played in 208.0 s",
    ] {
        assert!(artifact.section.contains(line), "missing {line}");
    }
    let cached = execute(&run, &runner, &spread(1.0)).unwrap();
    assert!(cached.section.contains("originally played in 208.0 s"));
    assert_eq!(runner.branch_calls.get(), 1);
}
