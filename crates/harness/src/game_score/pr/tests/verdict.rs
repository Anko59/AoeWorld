use super::*;
use crate::game_score::pr::{
    compare::compare,
    fixtures::{diverging, set, spread, standard, unmeasured, with_entry},
    spread::Entry,
};
use serde_json::{Value, json};

/// The branch against the base, with every judged number measured at a spread of 1 percent (a
/// tolerance of 5 percent) unless `spread` says otherwise.
pub(super) fn judged_with(base: &Value, branch: &Value, spread: &Spread) -> Verdicts {
    let diffs = compare(Some(base), branch);
    verdicts(&Facts {
        branch: Some(branch),
        crash: None,
        diffs: &diffs,
        spread,
        seeds: "one seed",
    })
}

pub(super) fn judged(base: &Value, branch: &Value) -> Verdicts {
    judged_with(base, branch, &spread(1.0))
}

pub(super) fn worse(branch: &mut Value, scenario: &str, window: &str) {
    set(
        branch,
        scenario,
        window,
        "service.arrival.marches_arrived_permille",
        json!(900),
    );
}

pub(super) fn has(verdicts: &Verdicts, needle: &str) -> bool {
    verdicts.lines.iter().any(|line| line.contains(needle))
}

pub(super) fn quiet(verdicts: &Verdicts) -> bool {
    verdicts.beyond.is_empty()
}

#[test]
fn a_small_count_that_moves_a_few_units_is_not_a_finding() {
    let mut base = standard();
    let mut branch = standard();
    set(
        &mut base,
        "late",
        "late",
        "service.planning.expired",
        json!(2),
    );
    set(
        &mut branch,
        "late",
        "late",
        "service.planning.expired",
        json!(7),
    );
    let verdicts = judged(&base, &branch);
    assert_eq!(verdicts.moved, 1);
    assert!(
        quiet(&verdicts),
        "2 to 7 is not a finding: {:?}",
        verdicts.lines
    );
    set(
        &mut branch,
        "late",
        "late",
        "service.planning.expired",
        json!(40),
    );
    assert!(judged(&base, &branch).beyond.len() == 1);
}

#[test]
fn a_number_that_stays_inside_the_range_it_showed_across_seeds_is_not_a_finding() {
    let mut base = standard();
    let mut branch = standard();
    set(
        &mut base,
        "late",
        "late",
        "service.planning.stuck",
        json!(100),
    );
    set(
        &mut branch,
        "late",
        "late",
        "service.planning.stuck",
        json!(135),
    );
    let wide = with_entry(
        spread(1.0),
        ("late", "late"),
        "planning.stuck",
        Entry {
            median: 100.0,
            mad_percent: 1.0,
            min: 60.0,
            max: 140.0,
        },
    );
    assert!(
        quiet(&judged_with(&base, &branch, &wide)),
        "inside 60 to 140"
    );
    assert!(judged(&base, &branch).beyond.len() == 1);
}

#[test]
fn a_larger_spread_widens_the_tolerance_to_twice_of_it() {
    let mut base = standard();
    let mut branch = standard();
    set(
        &mut base,
        "late",
        "late",
        "service.planning.stuck",
        json!(1000),
    );
    let noisy = |mad| {
        with_entry(
            spread(1.0),
            ("late", "late"),
            "planning.stuck",
            Entry {
                median: 1000.0,
                mad_percent: mad,
                min: 1000.0,
                max: 1000.0,
            },
        )
    };
    set(
        &mut branch,
        "late",
        "late",
        "service.planning.stuck",
        json!(1150),
    );
    assert!(
        quiet(&judged_with(&base, &branch, &noisy(10.0))),
        "+15% is inside 2 x 10%"
    );
    assert!(
        judged_with(&base, &branch, &noisy(3.0)).beyond.len() == 1,
        "+15% is beyond 2 x 3%"
    );
    set(
        &mut branch,
        "late",
        "late",
        "service.planning.stuck",
        json!(1040),
    );
    assert!(
        quiet(&judged_with(&base, &branch, &noisy(0.0))),
        "never under 5%: +4% is nothing"
    );
}

#[test]
fn a_number_nobody_measured_is_judged_at_twenty_five_percent() {
    let base = standard();
    let mut branch = standard();
    worse(&mut branch, "late", "late");
    assert!(
        quiet(&judged_with(&base, &branch, &unmeasured())),
        "-7.3% is under 25%"
    );
    set(
        &mut branch,
        "late",
        "late",
        "service.arrival.marches_arrived_permille",
        json!(700),
    );
    assert!(judged_with(&base, &branch, &unmeasured()).beyond.len() == 1);
}

#[test]
fn the_whole_window_is_shown_but_not_judged() {
    let base = standard();
    let mut branch = standard();
    worse(&mut branch, "natural", "whole");
    let verdicts = judged(&base, &branch);
    assert_eq!((verdicts.worse, verdicts.moved), (0, 1));
    assert!(quiet(&verdicts));
}

#[test]
fn each_number_beyond_its_spread_is_a_row_with_its_side() {
    let base = standard();
    let mut branch = standard();
    worse(&mut branch, "late", "late");
    set(
        &mut branch,
        "natural",
        "early",
        "service.arrival.march_ticks.p95",
        json!(40),
    );
    let verdicts = judged(&base, &branch);
    assert_eq!(verdicts.beyond.len(), 2);
    let find = |scenario: &str| {
        verdicts
            .beyond
            .iter()
            .find(|row| row.scenario == scenario)
            .expect("a row")
    };
    let worse = find("late");
    assert_eq!(
        (
            worse.scenario.as_str(),
            worse.window.as_str(),
            worse.number.as_str()
        ),
        ("late", "late", "share of marches arrived")
    );
    assert_eq!(
        (worse.base.as_str(), worse.branch.as_str()),
        ("97.1%", "90.0%")
    );
    assert_eq!(worse.change, "-7.3%");
    assert_eq!(worse.direction, Direction::Worse);
    let better = find("natural");
    assert_eq!(better.number, "march to arrival, p95 (ticks)");
    assert_eq!(better.direction, Direction::Better);
}

#[test]
fn one_line_says_whether_a_key_row_is_worse_beyond_its_spread() {
    let base = standard();
    let same = judged(&base, &base);
    assert!(
        has(&same, "**no key row worse** beyond its spread"),
        "{:?}",
        same.lines
    );
    assert!(!same.key_rows_worse);
    let summary = &same.summary;
    assert!(summary.ends_with("; no key row worse"), "{summary}");
    // The share of marches arrived is a key row: 900 per mille against the fixture's is worse.
    let mut branch = standard();
    worse(&mut branch, "natural", "early");
    let worse = judged(&base, &branch);
    assert!(worse.key_rows_worse, "{:?}", worse.lines);
    assert!(
        has(
            &worse,
            "**key rows worse or moved** beyond their spread: natural/early share of marches arrived"
        ),
        "{:?}",
        worse.lines
    );
    let summary = &worse.summary;
    assert!(summary.ends_with("; key rows worse or moved"), "{summary}");
    assert!(numbers::keys().contains(&"arrival.marches_arrived_permille"));
    // Kills have no better side: a key row that moves either way beyond its spread is flagged.
    for kills in [400, 100] {
        let mut branch = standard();
        set(
            &mut branch,
            "natural",
            "early",
            "service.fights.kills",
            json!(kills),
        );
        let fights = judged(&base, &branch);
        assert!(fights.regressions.is_empty());
        assert!(fights.summary.ends_with("; key rows worse or moved"));
        assert!(has(&fights, "**key rows worse or moved**"));
        assert!(
            has(&fights, "natural/early kills") && has(&fights, "(moved)"),
            "{kills}: {:?}",
            fights.lines
        );
    }
    // The counted cost per unit alive is a key row too, though it sits beside wall time.
    let counted = |per_unit: u64| {
        json!({"slice_ticks": 20, "instructions": 2_000_000, "per_tick": 100_000,
               "per_tick_main": 5_000, "per_tick_per_unit": per_unit})
    };
    let (mut base, mut branch) = (standard(), standard());
    crate::game_score::pr::fixtures::window_mut(&mut base, "natural", "early")["cost"]["counted"] =
        counted(1_000);
    crate::game_score::pr::fixtures::window_mut(&mut branch, "natural", "early")["cost"]["counted"] =
        counted(2_000);
    let costlier = judged(&base, &branch);
    assert_eq!(
        costlier.regressions[0].number,
        "cost.counted.per_tick_per_unit"
    );
    assert!(
        has(
            &costlier,
            "**key rows worse or moved** beyond their spread: natural/early instructions per tick per unit alive"
        ),
        "{:?}",
        costlier.lines
    );
}

fn counted(report: &mut Value) {
    set(
        report,
        "late",
        "late",
        "efficiency.basis",
        json!("instructions"),
    );
    set(
        report,
        "late",
        "late",
        "cost.instructions",
        json!(5_000_000),
    );
}

#[test]
fn in_the_same_game_a_cost_per_unit_of_service_that_grew_is_exact() {
    let (mut base, mut branch) = (standard(), standard());
    counted(&mut base);
    counted(&mut branch);
    set(
        &mut branch,
        "late",
        "late",
        "efficiency.per_arrival",
        json!(0.5700001),
    );
    let verdicts = judged(&base, &branch);
    assert!(verdicts.same_game, "no service number moved");
    assert_eq!(verdicts.beyond[0].number, "cost per arrival");
    assert_eq!(verdicts.beyond[0].change, "+0.0%");
    assert_eq!(verdicts.worse, 1);
}

#[test]
fn in_a_different_game_a_cost_per_unit_of_service_is_left_to_the_table() {
    let (mut base, mut branch) = (standard(), standard());
    counted(&mut base);
    counted(&mut branch);
    set(
        &mut branch,
        "late",
        "late",
        "efficiency.per_arrival",
        json!(0.9),
    );
    set(
        &mut branch,
        "late",
        "late",
        "service.size.units",
        json!(1_000),
    );
    let verdicts = judged(&base, &branch);
    assert!(!verdicts.same_game);
    assert_eq!(verdicts.moved, 1, "the cost is not a number of the game");
    assert!(quiet(&verdicts), "{:?}", verdicts.lines);
}

#[test]
fn runs_that_differ_between_worker_counts_are_named_with_the_first_tick() {
    let report = diverging(standard());
    let verdicts = judged(&report, &report);
    assert!(!verdicts.determinism_holds);
    assert!(
        has(
            &verdicts,
            "determinism: natural DIFFERENT GAMES at 1 worker and 15 workers, first differing tick 3209 (unit count 5 against 6)"
        ),
        "{:?}",
        verdicts.lines
    );
    assert!(
        has(&verdicts, "late at 1 worker and 15 workers"),
        "the other scenario still agrees"
    );
    assert!(
        verdicts.summary.contains("different games"),
        "{}",
        verdicts.summary
    );
}

#[test]
fn verdict_counts_changes_and_their_direction() {
    let base = standard();
    let same = judged(&base, &base);
    assert!(same.same_game && same.determinism_holds && !same.crashed);
    assert_eq!((same.worse, same.moved), (0, 0));

    let mut branch = standard();
    worse(&mut branch, "late", "late");
    set(
        &mut branch,
        "natural",
        "early",
        "service.economy.delivered_total",
        json!(43_000),
    );
    let v = judged(&base, &branch);
    assert!(!v.same_game);
    assert_eq!((v.moved, v.worse, v.improved), (2, 1, 0));
}

#[test]
fn a_shorter_march_beyond_the_spread_is_an_improvement() {
    let base = standard();
    let mut branch = standard();
    set(
        &mut branch,
        "late",
        "late",
        "service.arrival.march_ticks.p95",
        json!(40),
    );
    let verdicts = judged(&base, &branch);
    assert_eq!((verdicts.worse, verdicts.improved), (0, 1));
}
