use super::*;
use crate::game_score::pr::fixtures::{late, natural, report, set, standard, window_mut};
use serde_json::json;

fn find<'a>(diffs: &'a [ScenarioDiff], scenario: &str, window: &str) -> &'a WindowDiff {
    diffs
        .iter()
        .find(|diff| diff.id == scenario)
        .unwrap_or_else(|| panic!("no scenario {scenario}"))
        .windows
        .iter()
        .find(|w| w.id == window)
        .unwrap_or_else(|| panic!("no window {window}"))
}

fn paths(window: &WindowDiff) -> Vec<&str> {
    window.changed.iter().map(|row| row.path.as_str()).collect()
}

/// #2371, #2398: a counter the branch adds or retires is not moved, so the game stays the same.
#[test]
fn a_number_only_one_side_has_is_not_moved() {
    let base = standard();
    let mut branch = standard();
    window_mut(&mut branch, "natural", "early")["service"]["new_counter"] = json!(3);
    for (base, branch) in [(&base, &branch), (&branch, &base)] {
        let diffs = compare(Some(base), branch);
        let early = find(&diffs, "natural", "early");
        assert!(early.changed.is_empty(), "{:?}", paths(early));
        assert_eq!(early.one_sided.len(), 1);
        assert_eq!(find(&diffs, "natural", "middle").one_sided.len(), 0);
    }
    assert_eq!(one_sided_note(0), "");
    assert!(one_sided_note(3).contains("3 new or retired on this branch"));
}

#[test]
fn a_number_that_gains_or_loses_a_value_changes_without_a_direction() {
    let base = standard();
    let mut branch = standard();
    set(
        &mut branch,
        "natural",
        "early",
        "service.arrival.order_to_first_step_ticks.p50",
        json!(null),
    );
    let diffs = compare(Some(&base), &branch);
    let row = &find(&diffs, "natural", "early").changed[0];
    assert_eq!((row.base, row.branch), (Some(1.0), None));
    assert_eq!(row.percent(), None);
    assert_eq!(row.direction(), Direction::Neither);
}

#[test]
fn wall_time_and_memory_sit_beside_and_never_among_the_changed_numbers() {
    let base = standard();
    let mut branch = standard();
    set(
        &mut branch,
        "natural",
        "early",
        "cost.tick_seconds",
        json!(9.0),
    );
    set(
        &mut branch,
        "natural",
        "early",
        "cost.peak_memory_mib",
        json!(500),
    );
    let diffs = compare(Some(&base), &branch);
    let early = find(&diffs, "natural", "early");
    assert!(early.changed.is_empty(), "{:?}", early.changed);
    let noisy: Vec<&str> = early.noisy.iter().map(|row| row.path.as_str()).collect();
    for expected in [
        "cost.tick_seconds",
        "cost.tick_ms.p95",
        "cost.peak_memory_mib",
    ] {
        assert!(noisy.contains(&expected), "{expected} in {noisy:?}");
    }
    assert!(
        !noisy.contains(&"cost.instructions"),
        "no instruction count on either side: no row"
    );
}

#[test]
fn a_cost_per_unit_of_service_is_judged_on_instructions_and_left_out_on_wall_time() {
    let base = standard();
    let mut branch = standard();
    set(
        &mut branch,
        "natural",
        "early",
        "efficiency.per_arrival",
        json!(0.9),
    );
    let wall = compare(Some(&base), &branch);
    let early = find(&wall, "natural", "early");
    assert!(early.changed.is_empty(), "wall time is never judged");
    assert!(
        early.noisy.iter().all(|row| row.path.starts_with("cost.")),
        "and it is the seconds divided by a count: not shown twice"
    );

    let (mut base, mut branch) = (standard(), standard());
    for report in [&mut base, &mut branch] {
        set(
            report,
            "natural",
            "early",
            "efficiency.basis",
            json!("instructions"),
        );
        set(
            report,
            "natural",
            "early",
            "cost.instructions",
            json!(5_000_000),
        );
    }
    set(
        &mut branch,
        "natural",
        "early",
        "efficiency.per_arrival",
        json!(0.9),
    );
    let counted = compare(Some(&base), &branch);
    let early = find(&counted, "natural", "early");
    assert_eq!(paths(early), ["efficiency.per_arrival"]);
    assert_eq!(early.changed[0].direction(), Direction::Worse);
    assert_eq!(early.changed[0].label(), "cost per arrival");
    assert!(
        !early
            .noisy
            .iter()
            .any(|row| row.path == "cost.instructions"),
        "the count is hidden by gates/benchmark/rows.json: no run has one"
    );
}

#[test]
fn a_scenario_whose_definition_changed_is_not_compared() {
    let base = report(vec![natural(), late()]);
    let mut branch = report(vec![natural(), late()]);
    branch["scenarios"][0]["ticks"] = json!(8_000);
    let diffs = compare(Some(&base), &branch);
    match &diffs[0].status {
        Status::NotComparable(why) => assert!(why.contains("ticks"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        diffs[1].status,
        Status::Compared,
        "the other scenario still is"
    );
    let mut moved = report(vec![natural()]);
    moved["scenarios"][0]["windows"][0]["to_tick"] = json!(3_500);
    let diffs = compare(Some(&report(vec![natural()])), &moved);
    assert!(matches!(diffs[0].status, Status::NotComparable(_)));
}

#[test]
fn a_scenario_the_merge_base_lacks_has_no_base() {
    let base = report(vec![natural()]);
    let diffs = compare(Some(&base), &standard());
    assert_eq!(diffs[0].status, Status::Compared);
    assert_eq!(
        diffs[1].status,
        Status::NoBase("the merge base has no scenario late".to_owned())
    );
}

#[test]
fn a_number_the_table_does_not_know_is_compared_under_its_path() {
    let mut base = standard();
    let mut branch = standard();
    for report in [&mut base, &mut branch] {
        report["scenarios"][0]["windows"][0]["service"]["fights"]["charges"] = json!(3);
    }
    branch["scenarios"][0]["windows"][0]["service"]["fights"]["charges"] = json!(5);
    let diffs = compare(Some(&base), &branch);
    let row = &find(&diffs, "natural", "early").changed[0];
    assert_eq!(row.path, "fights.charges");
    assert_eq!(row.label(), "fights.charges");
    assert_eq!(row.direction(), Direction::Neither);
}

/// A staged scenario as the report holds it: one window that is the whole run, and `whole`.
fn staged() -> Value {
    let mut march = crate::game_score::pr::fixtures::scenario(
        "march",
        2_400,
        vec![
            crate::game_score::pr::fixtures::window("crossing", 0, 2_400),
            crate::game_score::pr::fixtures::window("whole", 0, 2_400),
        ],
    );
    for window in march["windows"].as_array_mut().expect("windows") {
        window["service"]["choke"] = json!({
            "units_sent": 800, "crossed": 800, "crossed_per_minute_peak": 776,
            "first_crossing_tick": 193, "last_crossing_tick": 1036, "waiting_near_side": 0,
            "standing_still_inside_ticks": 1738, "arrived_at_goal": 796, "all_arrived": false
        });
    }
    march
}

#[test]
fn a_whole_window_that_repeats_a_named_one_is_shown_once() {
    let diffs = compare(None, &report(vec![staged(), natural()]));
    let march: Vec<&str> = diffs[0].windows.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(march, ["crossing"], "the same ticks twice is one table");
    let natural: Vec<&str> = diffs[1].windows.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(
        natural,
        ["early", "middle", "whole"],
        "a whole run that is no window's span stays"
    );
    let base = report(vec![staged()]);
    let compared = compare(Some(&base), &base);
    assert_eq!(compared[0].windows.len(), 1);
}

#[test]
fn a_staged_scenario_alone_shows_its_choke_and_not_a_village_that_is_not_there() {
    let diffs = compare(None, &report(vec![staged()]));
    let rows = paths(&diffs[0].windows[0]);
    for wanted in [
        "choke.crossed",
        "choke.last_crossing_tick",
        "choke.arrived_at_goal",
    ] {
        assert!(rows.contains(&wanted), "{wanted}: {rows:?}");
    }
    for village in [
        "management.steward.orders",
        "management.captain.orders",
        "management.orders_by_issuer.rust_ai.orders",
        "economy.delivered_total",
        "size.idle_villagers_permille",
    ] {
        assert!(!rows.contains(&village), "{village}: {rows:?}");
    }
    // A fresh game alone keeps its village rows.
    let fresh = compare(None, &report(vec![natural()]));
    let natural_rows = paths(&fresh[0].windows[0]);
    assert!(natural_rows.contains(&"economy.delivered_total"));
    assert!(natural_rows.contains(&"management.steward.orders"));
}
