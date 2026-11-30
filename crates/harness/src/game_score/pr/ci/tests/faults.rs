//! The flow's faults and its reference run: what makes a run a fault (a crash, two runs of one game
//! that differ, never a number that moved) and what a run with nothing to compare with does.
use super::super::tests::{Scripted, run_for, stored, worse};
use super::super::*;
use crate::game_score::pr::fixtures::{diverging, spread, standard};
use std::cell::RefCell;

#[test]
fn a_run_with_nothing_to_compare_with_is_the_reference_for_the_pull_requests() {
    let home = tempfile::tempdir().expect("home");
    let mut run = run_for(home.path());
    run.base = None;
    run.base_key = None;
    let runner = Scripted::new(standard(), standard());
    let outcome = execute(&run, &runner, &spread(1.0)).expect("outcome");
    assert_eq!((runner.branch_calls.get(), runner.base_calls.get()), (1, 0));
    assert!(
        outcome.terminal.contains(
            "merge base: not available (nothing to compare with: this run is the reference for pull requests)"
        ),
        "{}",
        outcome.terminal
    );
    assert_eq!(outcome.base, None);
    assert!(
        outcome
            .summary
            .starts_with("informational: branch numbers only"),
        "{}",
        outcome.summary
    );
    assert!(
        stored(home.path(), "branch-key").is_some(),
        "the entry pull requests compare with"
    );
    assert_eq!(outcome.fault, None);
}

#[test]
fn only_a_crash_and_a_difference_between_runs_are_faults_never_a_number_that_moved() {
    // A home of its own for each case: a game state played once is found, not played again.
    let (home, apart, elsewhere) = (
        tempfile::tempdir().expect("home"),
        tempfile::tempdir().expect("home"),
        tempfile::tempdir().expect("home"),
    );
    let moved = execute(
        &run_for(home.path()),
        &Scripted::new(worse(), standard()),
        &spread(1.0),
    )
    .expect("moved");
    assert_eq!((moved.fault, moved.crashed), (None, false));

    let differ = execute(
        &run_for(apart.path()),
        &Scripted::new(diverging(standard()), standard()),
        &spread(1.0),
    )
    .expect("differ");
    assert!(
        differ
            .fault
            .as_deref()
            .is_some_and(|fault| fault.contains("played different games")),
        "{:?}",
        differ.fault
    );
    assert!(!differ.crashed);

    let mut scripted = Scripted::new(Value::Null, standard());
    scripted.branch = RefCell::new(None);
    scripted.crash = Some("the game score of this branch did not finish: panic".to_owned());
    let crashed = execute(&run_for(elsewhere.path()), &scripted, &spread(1.0)).expect("crashed");
    assert!(crashed.crashed);
    assert!(
        crashed
            .fault
            .as_deref()
            .is_some_and(|fault| fault.contains("crashed on this branch: the game score")),
        "{:?}",
        crashed.fault
    );
}

#[test]
fn the_section_names_the_run_that_played_it() {
    let home = tempfile::tempdir().expect("home");
    let mut run = run_for(home.path());
    run.run_link = Some("[run 9](https://github.com/o/r/actions/runs/9)".to_owned());
    run.notes.push("a note the caller adds".to_owned());
    let outcome =
        execute(&run, &Scripted::new(worse(), standard()), &spread(1.0)).expect("outcome");
    assert!(outcome.section.contains("The `game-score` job of [run 9]"));
    assert!(outcome.section.contains("- note: a note the caller adds"));
}
