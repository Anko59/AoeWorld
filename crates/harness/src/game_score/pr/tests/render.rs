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

fn hit() -> Source {
    Source::Cached {
        key: "ab".repeat(32),
        age_seconds: 3 * 3600,
        revision: "1".repeat(40),
        play_seconds: 200.0,
        lookup_seconds: 0.2,
    }
}

fn miss() -> Source {
    Source::Played {
        build_seconds: 143.0,
        play_seconds: 71.0,
        key: Some("cd".repeat(32)),
    }
}

/// The section and the terminal text of `branch` against `base`, played by run 7.
fn pages_of(
    base: Option<&Value>,
    branch: &Value,
    base_source: &Source,
    base_commit: Option<&str>,
) -> (String, String) {
    let diffs = compare(base, branch);
    let verdicts = verdicts(&Facts {
        branch: Some(branch),
        crash: None,
        diffs: &diffs,
        declarations: &[],
        unreadable: &[],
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
        branch_source: &miss(),
        base_source,
    };
    (section(&page), terminal(&page))
}

fn pages(base: Option<&Value>, branch: &Value, base_source: &Source) -> (String, String) {
    pages_of(base, branch, base_source, Some(BASE))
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
fn the_section_is_one_block_of_the_comment_that_names_its_run_and_both_commits() {
    let (section, _) = pages(Some(&standard()), &changed_branch(), &hit());
    assert!(section.starts_with(&format!("{MARKER}\n### Real-map games\n")));
    assert!(section.ends_with(&format!("{GAME_END}\n")));
    assert_eq!(section.matches(MARKER).count(), 1);
    assert!(
        section.contains(&format!(
            "The real-map games of {LINK}: merge base bbbbbbbbbbbb against this branch aaaaaaaaaaaa on map ce1c8d7e."
        )),
        "{section}"
    );
    assert!(section.contains("Explain each worse key row"));
}

#[test]
fn the_verdict_comes_first_then_the_numbers_beyond_their_spread_then_every_row() {
    let (section, _) = pages(Some(&standard()), &changed_branch(), &hit());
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
    let timing = section.find("**How long it took**").expect("timing");
    assert!(
        verdict < beyond && beyond < row && row < full && full < timing,
        "{section}"
    );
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
fn the_same_game_has_no_table_of_moves() {
    let (section, _) = pages(Some(&standard()), &standard(), &hit());
    assert!(section.contains("- **same game**: every number of every compared window"));
    assert!(!section.contains("Moved beyond their usual spread"));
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
    let (section, terminal) = pages(Some(&standard()), &branch, &hit());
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
        terminal.contains("planning.approached"),
        "the terminal shows every number that moved: {terminal}"
    );
    assert!(
        section.contains(&format!("[Add a row]({})", rows::RECIPE)),
        "the footer links the recipe: {section}"
    );
}

fn heavy() -> Value {
    let windows = (0..70)
        .map(|index| window(&format!("w{index}"), index, index + 1))
        .collect();
    report(vec![scenario("natural", 100, windows)])
}

/// Every whole number of the windows of `report` raised: every number moved, every cost too.
fn raised(report: &Value) -> Value {
    fn raise(value: &mut Value) {
        match value {
            Value::Object(map) => map.values_mut().for_each(raise),
            Value::Number(number) => {
                if let Some(whole) = number.as_u64() {
                    *value = json!(whole + 7);
                }
            }
            _ => {}
        }
    }
    let mut raised = report.clone();
    for window in raised["scenarios"][0]["windows"]
        .as_array_mut()
        .expect("windows")
    {
        raise(&mut window["service"]);
        raise(&mut window["cost"]);
    }
    raised
}

/// The text of the section's body at one fold, for `branch` against `base`.
fn folded(base: &Value, branch: &Value, fold: Fold) -> String {
    let diffs = compare(Some(base), branch);
    let verdicts = verdicts(&Facts {
        branch: Some(branch),
        crash: None,
        diffs: &diffs,
        declarations: &[],
        unreadable: &[],
        spread: &spread(1.0),
        seeds: "one seed",
    });
    body(
        &Page {
            head: HEAD,
            base: Some(BASE),
            map_hash: MAP,
            position: None,
            run_link: Some(LINK),
            branch: Some(branch),
            diffs: &diffs,
            verdicts: &verdicts,
            notes: &[],
            branch_source: &miss(),
            base_source: &hit(),
        },
        fold,
    )
}

#[test]
fn a_section_too_long_for_the_comment_drops_the_wall_times_then_the_full_table() {
    let heavy = heavy();
    let (section, _) = pages(Some(&heavy), &heavy, &hit());
    assert!(section.chars().count() <= SECTION_LIMIT);
    assert!(section.contains("**Every row**"));

    // Every number of seventy windows moved: the section is more than the comment can hold.
    let moved = raised(&heavy);
    let everything = folded(&heavy, &moved, Fold::Everything);
    let without_costs = folded(&heavy, &moved, Fold::WithoutCosts);
    assert!(everything.contains("| seconds inside the ticks |"));
    assert!(!without_costs.contains("| seconds inside the ticks |"));
    assert!(
        without_costs.contains("| units alive at the end |"),
        "the table is still there"
    );
    assert!(without_costs.chars().count() < everything.chars().count());
    assert!(
        everything.chars().count() > SECTION_LIMIT,
        "{}",
        everything.chars().count()
    );
    assert!(
        without_costs.chars().count() > SECTION_LIMIT,
        "{}",
        without_costs.chars().count()
    );

    let (section, _) = pages(Some(&heavy), &moved, &hit());
    assert!(
        section.chars().count() <= SECTION_LIMIT,
        "{}",
        section.chars().count()
    );
    assert!(section.ends_with(&format!("{GAME_END}\n")));
    assert!(
        section
            .contains("The full table is too long for a comment: `make game-score-pr` prints it.")
    );
    assert!(section.contains("**Verdict**"), "the verdict stays");
}

#[test]
fn without_a_merge_base_the_branch_stands_alone_and_says_why() {
    let (section, terminal) = pages(None, &standard(), &Source::Unavailable("no map".to_owned()));
    assert!(
        section.contains(
            "Not compared (no numbers for the merge base); the numbers of this branch alone:"
        ),
        "{section}"
    );
    assert!(
        section.contains("| share of marches arrived | 97.1% | 97.1% |"),
        "{section}"
    );
    assert!(terminal.contains("not compared (no numbers for the merge base); this branch alone:"));
}

#[test]
fn a_reference_run_has_no_merge_base_to_name() {
    let (section, _) = pages_of(
        None,
        &standard(),
        &Source::Unavailable("nothing to compare with".to_owned()),
        None,
    );
    assert!(
        section.contains("this branch aaaaaaaaaaaa on map ce1c8d7e, with nothing to compare with."),
        "{section}"
    );
    assert!(!section.contains("merge base (none)"));
}

#[test]
fn the_timing_list_closes_the_section() {
    let (section, terminal) = pages(Some(&standard()), &changed_branch(), &hit());
    assert!(
        section.contains(&format!(
            "\n- this branch: built in 143 s, played in 71 s, stored as entry cdcdcdcdcdcd\n{GAME_END}\n"
        )),
        "{section}"
    );
    assert!(!terminal.contains(GAME_END));
}

#[test]
fn a_bar_in_a_cell_cannot_break_the_table() {
    assert_eq!(cell("a | b\nc"), "a \\| b c");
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
    let (section, _) = pages(Some(&base), &counted(changed_branch(), 1067), &hit());
    let total = section.find("1,000 → 1,067").expect("the total");
    let line = section[total..].lines().nth(1).expect("the row under it");
    assert!(line.contains(rows::OTHER_GAME), "{line}");
    let said = section.matches(rows::OTHER_GAME).count();
    assert_eq!(said, 1, "not under the scenario whose game is the same");
    let (section, _) = pages(Some(&base), &counted(standard(), 1067), &hit());
    assert!(section.contains("**same game**"), "{section}");
    assert!(
        !section.contains(rows::OTHER_GAME),
        "the same game's total does"
    );
}

#[test]
fn the_instruction_note_says_the_slice_and_whether_a_count_repeats() {
    let with = |again: u64| {
        json!({"scenarios": [{"windows": [{"cost": {"counted": {
            "slice_ticks": 20, "over_ticks": 210, "instructions": 1000, "per_tick": 50, "again": again
        }}}]}]})
    };
    assert!(rows::counted_note(None, None).contains("left no report"));
    assert!(rows::counted_note(None, Some(&json!({"scenarios": []}))).contains("no Valgrind"));
    let same = rows::counted_note(None, Some(&with(1000)));
    assert!(
        same.contains("20 ticks spread over the first 210"),
        "{same}"
    );
    assert!(
        same.contains("1 of 1 windows gave the same count"),
        "{same}"
    );
    let apart = rows::counted_note(Some(&with(1001)), Some(&with(1000)));
    assert!(
        apart.contains("1 of 2 windows") && apart.contains("0.100%"),
        "{apart}"
    );
}

#[test]
fn a_new_counter_is_visible_from_its_first_game_without_a_comparison() {
    let base = standard();
    let mut branch = base.clone();
    window_mut(&mut branch, "natural", "early")["service"]["counters"]["domains_traded"] = json!(3);
    let (section, _) = pages(Some(&base), &branch, &hit());
    assert!(section.contains("| Town Centers and Castles handed over in deals | none → 3 |"));
    assert!(section.contains("**same game**"));
    assert!(section.contains("1 new or retired"));
}
