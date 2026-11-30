use super::*;
use crate::game_score::pr::{
    compare::compare,
    fixtures::{MAP, report, scenario, set, spread, standard, window},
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
    });
    let page = Page {
        head: HEAD,
        base: base_commit,
        map_hash: MAP,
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
        "service.arrival.arrived_permille",
        json!(900),
    );
    branch
}

#[test]
fn the_section_is_one_block_of_the_comment_that_names_its_run_and_both_commits() {
    let (section, _) = pages(Some(&standard()), &changed_branch(), &hit());
    assert!(section.starts_with(&format!("{MARKER}\n### Game score (informational)\n")));
    assert!(section.ends_with(&format!("{GAME_END}\n")));
    assert_eq!(section.matches(MARKER).count(), 1);
    assert!(
        section.contains(&format!(
            "The `game-score` job of {LINK}: merge base bbbbbbbbbbbb against this branch aaaaaaaaaaaa on map ce1c8d7e."
        )),
        "{section}"
    );
    assert!(section.contains("Nothing here gates the pull request"));
}

#[test]
fn the_verdict_comes_first_then_the_numbers_beyond_their_spread_then_the_folded_table() {
    let (section, _) = pages(Some(&standard()), &changed_branch(), &hit());
    let verdict = section.find("**Verdict**").expect("verdict");
    let beyond = section
        .find("**Moved beyond their usual spread**")
        .expect("the numbers that moved beyond their spread");
    let row = section
        .find("| natural/early | share of orders arrived | 97.1% | 90.0% | -7.3% | worse |")
        .expect("their row");
    let full = section
        .find("<details><summary>Full table: every scenario, every number that moved</summary>")
        .expect("the full table is folded");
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
fn the_numbers_the_table_does_not_name_are_collapsed_under_the_ones_it_does() {
    let mut branch = changed_branch();
    set(
        &mut branch,
        "natural",
        "early",
        "service.planning.approached",
        json!(4),
    );
    set(
        &mut branch,
        "natural",
        "early",
        "service.economy.income_faults",
        json!(1),
    );
    let (section, terminal) = pages(Some(&standard()), &branch, &hit());
    let named = section
        .find("| early | share of orders arrived |")
        .expect("named row");
    let details = section
        .find("<details><summary>2 more numbers changed")
        .expect("the tail is collapsed");
    let tail = section
        .find("| early | planning.approached | 0 | 4 | new |")
        .expect("tail row");
    assert!(named < details && details < tail, "{section}");
    assert!(
        terminal.contains("planning.approached"),
        "the terminal shows every number: {terminal}"
    );
    let one = pages(
        Some(&standard()),
        &{
            let mut one = standard();
            set(
                &mut one,
                "natural",
                "early",
                "service.planning.approached",
                json!(4),
            );
            one
        },
        &hit(),
    )
    .0;
    assert!(
        one.contains("<details><summary>1 more number changed"),
        "{one}"
    );
}

fn heavy() -> Value {
    let windows = (0..20)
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
    });
    body(
        &Page {
            head: HEAD,
            base: Some(BASE),
            map_hash: MAP,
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
fn a_section_too_long_for_the_comment_drops_the_full_table() {
    let heavy = heavy();
    let (section, _) = pages(Some(&heavy), &heavy, &hit());
    assert!(section.chars().count() <= SECTION_LIMIT);
    assert!(section.contains("Full table"));
    assert!(
        !section.contains("Wall time and memory"),
        "wall time and memory are never compared between two runners"
    );

    // Every number of twenty windows moved: the section is more than the comment can hold.
    let moved = raised(&heavy);
    let everything = folded(&heavy, &moved, Fold::Everything);
    assert!(
        everything.chars().count() > SECTION_LIMIT,
        "{}",
        everything.chars().count()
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
        section.contains("| late | share of orders arrived | - | 97.1% | - |"),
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
fn every_state_played_has_a_line_that_says_what_it_is() {
    use crate::game_score::states::describe::{Description, Layer};
    let mut report = standard();
    let description = Description {
        game_seconds: 1_500,
        units: 31_204,
        seats: 100,
        seats_alive: 87,
        villagers: 1_000,
        idle_villagers: 31,
        soldiers: 500,
        idle_soldiers: 112,
        stewards: Layer {
            seats: 40,
            units: 52,
            orders: 900,
        },
        ..Description::default()
    };
    report["scenarios"]
        .as_array_mut()
        .expect("scenarios")
        .push(json!({
            "id": "state-late",
            "start": {"kind": "state", "moment": "late", "description": description},
            "seats": 100,
            "ticks": 500,
            "windows": []
        }));
    let (section, terminal) = pages(Some(&standard()), &report, &hit());
    for text in [&section, &terminal] {
        for expected in [
            "state-late: game time 25:00, 31,204 units",
            "87 of 100 seats alive",
            "3.1% of 1,000 villagers idle",
            "22.4% of 500 soldiers idle",
            "Steward in 40 seats",
            "no General",
        ] {
            assert!(text.contains(expected), "{expected:?} is not in {text}");
        }
    }
    assert!(section.contains("**Game states played**"), "{section}");
    let (without, _) = pages(Some(&standard()), &standard(), &hit());
    assert!(
        !without.contains("Game states played"),
        "no state, no heading"
    );
}
