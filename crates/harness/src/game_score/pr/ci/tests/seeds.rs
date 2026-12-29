//! A red stage is judged on the middle of five seeds, both ways: a move of seed 1 alone goes, a
//! move that every seed shows stays.
use super::super::super::tests::{Scripted, run_for, stored, worse};
use super::super::super::{BranchPlayed, Outcome, execute};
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

    fn play_base(&self, run: &Run) -> Result<Value, BoxError> {
        self.first.play_base(run)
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

fn judged(first: Value, others: Option<Played>) -> (Outcome, Vec<u64>, Option<Value>) {
    let home = tempfile::tempdir().expect("home");
    let run = run_for(home.path());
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
    let (outcome, asked, kept) = judged(worse(), seeds([971, 960, 975, 980]));
    assert_eq!(asked, SEEDS);
    assert!(outcome.regressions.is_empty(), "{:?}", outcome.regressions);
    assert!(
        outcome.section.contains("late arrived -7.3%"),
        "what seed 1 showed is still told: {}",
        outcome.section
    );
    assert_eq!(kept, Some(worse()));
}

#[test]
fn a_move_that_the_other_seeds_show_too_stays_red_and_says_what_it_was_judged_on() {
    let (outcome, _, _) = judged(worse(), seeds([890, 905, 971, 880]));
    assert_eq!(outcome.regressions.len(), 1);
    assert_eq!(outcome.regressions[0].number, "arrived");
    assert!(
        outcome
            .section
            .contains("| 97.1% | 90.0% | -7.3% | worse |")
            && outcome.section.contains("the middle of five seeds"),
        "the middle of 88.0, 89.0, 90.0, 90.5 and 97.1 is 90.0: {}",
        outcome.section
    );
}

/// The longest wait for a route follows one unit: on `dev` 7, 1,239, 7, 26 and 7 ticks at seeds 1
/// to 5, on a branch 166, 1,269, 389, 1 and 320 (2921). The middle values are 7 and 320.
#[test]
fn the_longest_wait_is_judged_by_how_far_the_merge_base_throws_it_and_a_sum_is_not() {
    let judge = |path: &str, base: [u64; 5]| {
        let late = |value: u64| {
            let mut report = standard();
            set(&mut report, "late", "late", path, json!(value));
            report
        };
        let home = tempfile::tempdir().expect("home");
        let run = run_for(home.path());
        let runner = Seeded {
            first: Scripted::new(late(166), late(base[0])),
            others: RefCell::new(Some(Played {
                branch: [1_269, 389, 1, 320].map(late).into(),
                base: base[1..].iter().map(|&value| late(value)).collect(),
            })),
            asked: RefCell::default(),
        };
        let outcome = execute(&run, &runner, &spread(1.0)).expect("outcome");
        assert_eq!(runner.asked.into_inner(), SEEDS);
        outcome.regressions
    };
    let wait = "service.planning.wait_p95_ticks_peak";
    assert!(judge(wait, [7, 1_239, 7, 26, 7]).is_empty());
    let steady = judge(wait, [7, 9, 7, 26, 7]);
    assert_eq!(steady.len(), 1, "every game of the merge base is short");
    assert_eq!(steady[0].number, "wait-p95");
    let sum = judge("service.planning.stuck", [7, 1_239, 7, 26, 7]);
    assert_eq!(
        sum.len(),
        1,
        "orders without a way are a sum over many units"
    );
    assert_eq!(sum[0].number, "stuck");
}

#[test]
fn seeds_that_cannot_be_played_leave_the_verdict_of_the_first_and_say_so() {
    let (outcome, asked, _) = judged(worse(), None);
    assert_eq!(asked, SEEDS);
    assert_eq!(outcome.regressions.len(), 1);
    assert!(
        outcome
            .section
            .contains("judged at one seed: no other was played (the machine is full)"),
        "{}",
        outcome.section
    );
}

#[test]
fn nothing_is_played_again_without_a_red_effect() {
    assert!(judged(standard(), None).1.is_empty(), "the same game");
    assert!(judged(arrived(960), None).1.is_empty(), "within its spread");
}

#[test]
fn a_stage_names_its_saved_position_beside_the_map() {
    let section = judged(standard(), None).0.section;
    assert!(
        section.contains("on map ce1c8d7e, saved position list.\n\n**Verdict**"),
        "{section}"
    );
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
