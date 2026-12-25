//! A red stage is judged on the middle of five seeds, both ways: a move of seed 1 alone goes, a
//! move that every seed shows stays.
use super::super::super::tests::{Scripted, run_for, stored, worse};
use super::super::super::{BasePlayed, BranchPlayed, Outcome, execute};
use super::super::staged::Staged;
use super::*;
use crate::game_score::pr::fixtures::{set, spread, standard, window_mut};
use serde_json::json;
use std::cell::RefCell;

/// A scripted runner whose other seeds are given.
struct Seeded {
    first: Scripted,
    others: RefCell<Option<Played>>,
    asked: RefCell<Vec<u64>>,
}

impl Runner for Seeded {
    fn play_branch(&self, run: &Run) -> Result<BranchPlayed, BoxError> {
        self.first.play_branch(run)
    }

    fn play_base(&self, run: &Run, scenarios: &[String]) -> Result<BasePlayed, BoxError> {
        self.first.play_base(run, scenarios)
    }

    fn play_seeds(&self, _: &Run, seeds: &[u64]) -> Result<Played, BoxError> {
        self.asked.borrow_mut().extend(seeds);
        self.others
            .borrow_mut()
            .take()
            .ok_or_else(|| "the machine is full".into())
    }
}

fn arrived(permille: u64) -> Value {
    let mut report = standard();
    let path = "service.arrival.marches_arrived_permille";
    set(&mut report, "late", "late", path, json!(permille));
    report
}

fn judged(first: Value, others: Option<Played>, stage: bool) -> (Outcome, Vec<u64>, Option<Value>) {
    let home = tempfile::tempdir().expect("home");
    let mut run = run_for(home.path());
    run.stage = stage.then(|| Staged {
        scenario: "late".to_owned(),
        directory: "/stages".into(),
        map_hash: "map".to_owned(),
        list_hash: "list".to_owned(),
        asked: false,
    });
    let runner = Seeded {
        first: Scripted::new(first, standard()),
        others: RefCell::new(others),
        asked: RefCell::default(),
    };
    let outcome = execute(&run, &runner, &spread(1.0)).expect("outcome");
    let kept = stored(home.path(), "branch-key").map(|entry| entry.report);
    (outcome, runner.asked.into_inner(), kept)
}

fn seeds(branch: [u64; 4]) -> Option<Played> {
    Some(Played {
        branch: branch.map(arrived).into(),
        base: vec![standard(); 4],
    })
}

#[test]
fn a_move_of_the_first_seed_alone_is_no_regression_after_the_other_seeds() {
    let (outcome, asked, kept) = judged(worse(), seeds([971, 960, 975, 980]), true);
    assert_eq!(asked, SEEDS);
    assert!(outcome.regressions.is_empty(), "{:?}", outcome.regressions);
    assert!(
        outcome.terminal.contains("late arrived -7.3%"),
        "what seed 1 showed is still told: {}",
        outcome.terminal
    );
    assert_eq!(
        kept,
        Some(worse()).map(|r| super::super::super::cache::slim(&r))
    );
}

#[test]
fn a_move_that_the_other_seeds_show_too_stays_red_and_says_what_it_was_judged_on() {
    let (outcome, _, _) = judged(worse(), seeds([890, 905, 971, 880]), true);
    assert_eq!(outcome.regressions.len(), 1);
    assert_eq!(outcome.regressions[0].number, "arrived");
    assert!(
        outcome.terminal.contains("97.1% to 90.0%")
            && outcome
                .terminal
                .contains("(the middle of five seeds; usually within"),
        "the middle of 88.0, 89.0, 90.0, 90.5 and 97.1 is 90.0: {}",
        outcome.terminal
    );
}

#[test]
fn seeds_that_cannot_be_played_leave_the_verdict_of_the_first_and_say_so() {
    let (outcome, asked, _) = judged(worse(), None, true);
    assert_eq!(asked, SEEDS);
    assert_eq!(outcome.regressions.len(), 1);
    assert!(
        outcome
            .terminal
            .contains("judged at one seed: no other was played (the machine is full)"),
        "{}",
        outcome.terminal
    );
}

#[test]
fn nothing_is_played_again_without_a_red_effect_or_outside_a_stage() {
    assert!(judged(standard(), None, true).1.is_empty(), "the same game");
    assert!(
        judged(arrived(960), None, true).1.is_empty(),
        "within its spread"
    );
    assert!(judged(worse(), None, false).1.is_empty(), "not a stage");
}

#[test]
fn a_seed_that_lacks_a_window_or_did_not_come_back_is_an_error_not_a_middle_of_fewer() {
    assert!(settled(&standard(), &vec![standard(); 3]).is_err());
    let mut renamed = vec![standard(); 4];
    window_mut(&mut renamed[2], "late", "late")["id"] = json!("other");
    let error = settled(&standard(), &renamed).expect_err("a window is missing");
    assert!(
        error.to_string().contains("a seed has no window"),
        "{error}"
    );
}

#[test]
fn the_other_seeds_play_one_worker_and_count_nothing() {
    let flags = super::super::super::real::seed_flags(
        &run_for(std::path::Path::new("/h")),
        3,
        std::path::Path::new("/o/report.json"),
    )
    .join(" ");
    assert!(
        flags.contains("--seed 3 --workers 1 --no-orders"),
        "{flags}"
    );
    assert!(!flags.contains("--count"), "{flags}");
}

#[test]
fn each_side_keeps_its_own_program_and_a_rebuild_sees_its_own_files() {
    use super::super::super::real::{freshen, kept};
    use std::{fs, time::SystemTime};
    let run = run_for(std::path::Path::new("/h"));
    let base_key = run.base_key.as_deref().expect("a base");
    assert_ne!(kept(&run, &run.branch_key), kept(&run, base_key));

    // Files older than the other side's build are what Cargo would take for built.
    let root = tempfile::tempdir().expect("root");
    let sources = ["core/build.rs", "core/src/lib.rs", "harness/src/main.rs"];
    for source in sources {
        let path = root.path().join("crates").join(source);
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        let file = fs::File::create(&path).expect("source");
        file.set_modified(SystemTime::UNIX_EPOCH).expect("old");
    }
    let other_build = SystemTime::now();
    std::thread::sleep(std::time::Duration::from_millis(20));
    freshen(root.path()).expect("freshened");
    for source in sources {
        let path = root.path().join("crates").join(source);
        let modified = fs::metadata(&path).and_then(|meta| meta.modified());
        assert!(modified.expect("time") > other_build, "{source}");
    }
}

#[test]
fn a_merge_base_built_into_the_shared_target_leaves_both_sides_to_compile() {
    use super::super::super::real::build_beside;
    use std::{fs, path::Path, time::SystemTime};
    let checkout = || {
        let root = tempfile::tempdir().expect("root");
        let source = root.path().join("crates/core/src/lib.rs");
        fs::create_dir_all(source.parent().expect("parent")).expect("folder");
        let file = fs::File::create(&source).expect("source");
        file.set_modified(SystemTime::UNIX_EPOCH).expect("old");
        root
    };
    let modified = |root: &Path| {
        let source = root.join("crates/core/src/lib.rs");
        fs::metadata(source).and_then(|meta| meta.modified())
    };
    let pause = || std::thread::sleep(std::time::Duration::from_millis(20));

    let (branch, base) = (checkout(), checkout());
    // The early stage built the branch, and the merge base's files are from before that.
    let branch_built = SystemTime::now();
    pause();
    let shared = branch.path().join("target");
    let base_built = build_beside(branch.path(), (base.path(), &shared), || {
        let seen = modified(base.path()).expect("time");
        assert!(seen > branch_built, "the merge base is compiled");
        pause();
        let built = SystemTime::now();
        pause();
        built
    })
    .expect("built");
    // The middle stage of the same job builds the branch again.
    let next = modified(branch.path()).expect("time");
    assert!(next > base_built, "the branch is compiled after it");
}
