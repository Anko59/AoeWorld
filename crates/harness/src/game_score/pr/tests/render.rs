use super::*;
use crate::game_score::pr::{
    compare::compare,
    fixtures::{MAP, report, scenario, set, spread, standard, window, window_mut},
    verdict::{Facts, verdicts},
};
use serde_json::json;

const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const LINK: &str = "[run 7](https://github.com/o/r/actions/runs/7)";

/// The section of `branch` against `base`, played by run 7.
fn pages_of(base: Option<&Value>, branch: &Value, base_commit: Option<&str>) -> String {
    let diffs = compare(base, branch);
    let verdicts = verdicts(&Facts {
        branch: Some(branch),
        crash: None,
        diffs: &diffs,
        spread: &spread(1.0),
        seeds: "one seed",
    });
    let page = Page {
        head: HEAD,
        base: base_commit,
        map_hash: MAP,
        position: None,
        run_link: Some(LINK),
        branch: Some(branch),
        diffs: &diffs,
        verdicts: &verdicts,
        notes: &["a note".to_owned()],
    };
    section(&page)
}

fn pages(base: Option<&Value>, branch: &Value) -> String {
    pages_of(base, branch, Some(BASE))
}

fn changed_branch() -> Value {
    let mut branch = standard();
    set(
        &mut branch,
        "natural",
        "early",
        "service.arrival.marches_arrived_permille",
        json!(900),
    );
    branch
}

#[test]
fn the_report_names_its_run_and_both_commits() {
    let section = pages(Some(&standard()), &changed_branch());
    assert!(section.starts_with("### Real-map games\n"));
    assert!(
        section.contains(&format!(
            "The real-map games of {LINK}: dev before bbbbbbbbbbbb against dev after aaaaaaaaaaaa on map ce1c8d7e."
        )),
        "{section}"
    );
    assert!(section.contains("**Verdict**"));
}

#[test]
fn the_verdict_comes_first_then_the_numbers_beyond_their_spread_then_every_row() {
    let section = pages(Some(&standard()), &changed_branch());
    let verdict = section.find("**Verdict**").expect("verdict");
    let beyond = section
        .find("**Moved beyond their usual spread**")
        .expect("the numbers that moved beyond their spread");
    let row = section
        .find("| natural/early | share of marches arrived | 97.1% | 90.0% | -7.3% | worse |")
        .expect("their row");
    let full = section
        .find("**Every row**")
        .expect("the table of every row");
    assert!(verdict < beyond && beyond < row && row < full, "{section}");
    assert!(
        section.contains("- **different game**: 1 numbers moved, 1 beyond their usual spread"),
        "{section}"
    );
    let verdict_lines = &section[verdict..beyond];
    assert!(
        !verdict_lines.contains("moved beyond its usual spread"),
        "the number is in the table, not in a line too: {verdict_lines}"
    );
}

#[test]
fn every_row_of_the_file_is_visible_timings_last_with_both_values_and_bold_beyond_its_spread() {
    let mut branch = changed_branch();
    set(
        &mut branch,
        "natural",
        "early",
        "service.planning.approached",
        json!(4),
    );
    let section = pages(Some(&standard()), &branch);
    assert!(
        !section.contains("<details>"),
        "nothing is folded: {section}"
    );
    assert!(
        section.contains("| number | early | middle | whole |"),
        "{section}"
    );
    let moved = section
        .find("| share of marches arrived | **97.1% → 90.0%** | 97.1% | 97.1% |")
        .expect("a moved row: both values, bold beyond its spread");
    let units = section
        .find("| units alive at the end |")
        .expect("an unchanged effect row");
    let label = section
        .find(rows::TIMINGS)
        .expect("runner timings under their label");
    let timing = section
        .find("| seconds inside the ticks | 6.748 | 6.748 | 6.748 |")
        .expect("a timing row, one value when both sides agree");
    assert!(
        units < moved && moved < label && label < timing,
        "effects, then runner timings last: {section}"
    );
    assert!(
        !section.contains("planning.approached"),
        "a hidden number stays out of the comment: {section}"
    );
    assert!(
        section.contains(&format!("[Add a row]({})", rows::RECIPE)),
        "the footer links the recipe: {section}"
    );
}

#[test]
fn the_total_of_another_game_is_not_the_cost_of_the_change() {
    let counted = |mut report: Value, per_tick: u64| {
        for (scenario, id) in [("natural", "early"), ("late", "late")] {
            let window = window_mut(&mut report, scenario, id);
            window["cost"]["counted"] = json!({"slice_ticks": 20, "per_tick": per_tick});
        }
        report
    };
    let base = counted(standard(), 1000);
    let section = pages(Some(&base), &counted(changed_branch(), 1067));
    let total = section.find("1,000 → 1,067").expect("the total");
    let line = section[total..].lines().nth(1).expect("the row under it");
    assert!(line.contains(rows::OTHER_GAME), "{line}");
    let said = section.matches(rows::OTHER_GAME).count();
    assert_eq!(said, 1, "not under the scenario whose game is the same");
    let section = pages(Some(&base), &counted(standard(), 1067));
    assert!(section.contains("**same game**"), "{section}");
    assert!(
        !section.contains(rows::OTHER_GAME),
        "the same game's total does"
    );
}

#[test]
fn the_instruction_note_says_which_ticks_were_counted() {
    assert!(rows::counted_note(None, None).contains("left no report"));
    assert!(rows::counted_note(None, Some(&json!({"scenarios": []}))).contains("no Valgrind"));
    let report = json!({"scenarios": [{"windows": [{"cost": {"counted": {
        "slice_ticks": 20, "over_ticks": 210, "instructions": 1000, "per_tick": 50
    }}}]}]});
    assert!(rows::counted_note(None, Some(&report)).contains("20 ticks spread over the first 210"));
}

#[test]
fn a_new_counter_is_visible_from_its_first_game_without_a_comparison() {
    let base = standard();
    let mut branch = base.clone();
    window_mut(&mut branch, "natural", "early")["service"]["counters"]["domains_traded"] = json!(3);
    let section = pages(Some(&base), &branch);
    assert!(section.contains("| Town Centers and Castles handed over in deals | none → 3 |"));
    assert!(section.contains("**same game**"));
    assert!(section.contains("1 new or retired"));
}

#[test]
fn the_comment_names_the_increase_from_the_same_stage_and_the_largest_phase() {
    let report_at = |cost, combat, per_unit| {
        let mut window = window("measure", 1200, 1800);
        window["cost"]["counted"] = json!({"per_tick": cost, "per_tick_per_unit": per_unit, "phases": {"combat": combat, "orders": 50}});
        report(vec![scenario("stage-late", 1800, vec![window])])
    };
    let base = report_at(1000, 100, 100);
    let mut branch = report_at(1200, 300, 90);
    let text = pages(Some(&base), &branch);
    assert!(text.contains("Instructions per tick +20.0%"), "{text}");
    assert!(text.contains("Per unit alive -10.0%"));
    assert!(text.contains("Largest increase in combat (+200 instructions per tick)"));
    branch["header"]["map_hash"] = json!("another");
    assert!(!pages(Some(&base), &branch).contains("Largest increase"));
}
