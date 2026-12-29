use super::{costs, head, mark, of_others};
use crate::perf_comment::{GAME_BEGIN, GAME_END};

/// The map and the saved position most parts of these tests start from.
const HERE: &str = "e5207581, saved position ed315617";
const TOTAL: &str = "instructions per tick, all threads (Callgrind, the first ticks of the window)";

/// One stage's part of a comment: its total and units as cells, and more rows.
fn part(stage: &str, map: &str, total: &str, units: &str, rows: &str) -> String {
    format!(
        "#### The {stage} stage (game tick 18000)\n\nThe real-map games of [run 7](x): merge base \
         330899421c48 against this branch 3c424d65b55b on map {map}. Explain each worse key row.\n\n\
         | number | measure | whole |\n|---|---|---|\n| {TOTAL} | {total} | - |\n\
         | instructions per tick, the loop's thread only (the tick works on other threads) | 9 | - |\n\
         | instructions per tick per unit alive | 4,862 | - |\n{rows}\
         | units alive at the end | {units} | 1 |"
    )
}

fn comment(parts: &[String]) -> String {
    format!(
        "<!-- aoe-perf-comment -->\n{GAME_BEGIN}\n### Real-map games\n\n{}\n{GAME_END}\n\nrest",
        parts.join("\n\n")
    )
}

/// `count` comments whose early stage went from 21.3 to 21.5 million from `HERE`.
fn recent(count: usize) -> Vec<String> {
    let early = part("early", HERE, "21,300,000 → 21,500,000", "4,413", "");
    let late = part("late", HERE, "330,000,000", "49,741", "");
    vec![comment(&[early, late]); count]
}

fn early(total: &str) -> String {
    part("early", HERE, total, "4,413 → 4,417", "")
}

#[test]
fn a_stage_dearer_than_every_recent_game_stands_first_with_both_figures_and_the_range() {
    let late = part("late", HERE, "331,000,000", "49,741", "");
    let early = early("21,336,778 → 24,987,641");
    let text = head(&[("late", &late), ("early", &early)], &recent(5));
    assert_eq!(
        text,
        "> [!WARNING]\n> Worth a look, not yet a finding: only a few ticks are counted, and one short \
         burst in them moves the number.\n>\n> - **The early stage costs 25.0 million \
         instructions per tick, above its recent range of 21.3 to 21.5 million** (5 batches \
         and their bases on map e5207581, saved position ed315617 at this size). Its merge base costs 21.3 million \
         (+17.1%). The daily run breaks down the cost by phase. <!-- aoe-cost-outside early -->\n\n\
         Instructions per tick against recent batches: late 331.0 million, inside 330.0 to \
         330.0."
    );
}

#[test]
fn the_phase_that_rose_most_is_named_when_both_sides_were_counted_by_phase() {
    let rows = "| instructions per tick: movement (Callgrind, every thread, by phase) | 5,000,000 → 5,400,000 | - |\n\
                | instructions per tick: Steward and offices (Callgrind, every thread, by phase) | 900,000 → **3,800,000** | - |\n";
    let now = part("early", HERE, "21,300,000 → 24,600,000", "4,413", rows);
    let text = head(&[("early", &now)], &recent(4));
    assert!(
        text.contains("Largest rise by phase: Steward and offices, 0.9 to 3.8 million."),
        "{text}"
    );
}

#[test]
fn a_count_within_two_percent_of_the_range_does_not_stand_out() {
    let text = head(&[("early", &early("21,300,000 → 21,900,000"))], &recent(4));
    assert_eq!(
        text,
        "Instructions per tick against recent batches: early 21.9 million, inside 21.3 to 21.5."
    );
}

#[test]
fn another_map_size_or_way_of_counting_and_few_games_are_too_new_to_compare() {
    let elsewhere = part(
        "early",
        "c1f48914, saved position 0aa1b2c3",
        "40,000,000",
        "4,413",
        "",
    );
    let grown = part("early", HERE, "40,000,000", "9,000", "");
    let spread = early("40,000,000").replace("the first ticks", "a few ticks");
    for (now, comments) in [
        (&spread, recent(9)),
        (&elsewhere, recent(9)),
        (&grown, recent(9)),
        (&early("40,000,000"), recent(3)),
    ] {
        let text = head(&[("early", now)], &comments);
        assert!(text.contains("too new to compare"), "{text}");
        assert!(!text.contains("WARNING"), "{text}");
    }
}

#[test]
fn a_marked_pull_request_does_not_widen_the_range_but_its_merge_base_counts() {
    let dear = part("early", HERE, "22,000,000 → 26,000,000", "4,413", "");
    let mut comments = recent(4);
    comments.push(comment(&[dear]).replace("rest", &mark("early")));
    let text = head(&[("early", &early("21,300,000 → 25,000,000"))], &comments);
    assert!(
        text.contains("recent range of 21.3 to 22.0 million"),
        "{text}"
    );
}

#[test]
fn only_the_newest_twelve_games_make_the_range() {
    let old = part("early", HERE, "30,000,000", "4,413", "");
    let mut comments = recent(12);
    comments.push(comment(&[old]));
    let text = head(&[("early", &early("21,300,000 → 25,000,000"))], &comments);
    assert!(
        text.contains("21.3 to 21.5 million** (12 batches and their bases"),
        "{text}"
    );
}

#[test]
fn the_range_starts_after_the_last_big_saving() {
    let at = |total: &str| comment(&[part("late", HERE, total, "49,741", "")]);
    let now = part("late", HERE, "328,000,000", "49,741", "");
    let mut comments = vec![at("233,000,000 → 244,000,000"); 4];
    comments.extend(vec![at("330,000,000 → 339,000,000"); 8]);
    let text = head(&[("late", &now)], &comments);
    assert!(
        text.contains(
            "above its recent range of 233.0 to 244.0 million** (4 batches and their bases"
        ),
        "{text}"
    );
    let few = head(&[("late", &now)], &comments[1..]);
    assert!(
        few.contains("too new to compare (3 games on map e5207581"),
        "{few}"
    );
}

#[test]
fn a_stage_that_moved_with_dev_says_so_and_a_cheaper_one_is_no_warning() {
    let moved = head(&[("early", &early("24,900,000 → 25,000,000"))], &recent(4));
    assert!(moved.contains("above its recent range"), "{moved}");
    assert!(
        moved.contains("Its merge base costs 24.9 million: `dev` had moved before this change."),
        "{moved}"
    );
    let cheaper = head(&[("early", &early("21,300,000 → 15,000,000"))], &recent(4));
    assert!(cheaper.starts_with("> [!NOTE]"), "{cheaper}");
    assert!(cheaper.contains("below its recent range"), "{cheaper}");
    assert!(cheaper.contains("(-29.6%)."), "{cheaper}");
}

#[test]
fn a_stage_without_a_merge_base_has_no_base_and_one_not_played_is_not_counted() {
    let alone = early("25,000,000").replace(
        "| number |",
        "Not compared (no numbers for the merge base); the numbers of this branch alone:\n\n| number |",
    );
    let read = costs(&alone).expect("costs");
    assert_eq!((read.base, read.branch), (None, 25_000_000.0));
    let text = head(
        &[("early", &alone), ("late", "#### The late stage\n\nlost")],
        &recent(4),
    );
    assert!(text.contains("Its merge base was not counted."), "{text}");
    assert!(text.ends_with("late not counted."), "{text}");
}

#[test]
fn only_the_workflows_comments_of_other_pull_requests_count() {
    let entry = |login: &str, number: u64, body: &str| {
        serde_json::json!({
            "user": { "login": login },
            "issue_url": format!("https://api.github.com/repos/a/b/issues/{number}"),
            "body": body,
        })
    };
    let game = format!("{GAME_BEGIN} other");
    let page = serde_json::json!([
        entry("github-actions[bot]", 21, &game),
        entry("github-actions[bot]", 921, &game),
        entry("someone", 922, &game),
        entry("github-actions[bot]", 923, "a review"),
    ]);
    let read = of_others(&page.to_string(), &[21]).expect("page");
    assert_eq!(read, [game]);
    assert!(of_others("not json", &[21]).is_err());
}

#[test]
fn a_game_from_another_saved_position_stays_out_of_the_range_and_the_head_says_it_changed() {
    // The same map, stage and size, and a cost that would widen the range (#2996).
    let before = "e5207581, saved position 3fd8f5a9";
    let old = part("early", before, "15,000,000", "4,413", "");
    let mut comments = vec![comment(std::slice::from_ref(&old)); 3];
    comments.extend(recent(4));
    let text = head(&[("early", &early("21,300,000 → 25,000,000"))], &comments);
    assert!(
        text.starts_with(
            "**The saved position changed** since the newest earlier comment (early): do not \
             compare with comments that name another position.\n\n> [!WARNING]"
        ),
        "{text}"
    );
    assert!(
        text.contains("recent range of 21.3 to 21.5 million** (4 batches and their bases"),
        "{text}"
    );
    let new = head(
        &[("early", &early("21,300,000"))],
        &vec![comment(&[old]); 9],
    );
    assert!(
        new.contains(
            "too new to compare (0 games on map e5207581, saved position ed315617 at this size"
        ),
        "{new}"
    );
}

#[test]
fn only_the_newest_earlier_comment_of_a_stage_decides_whether_its_position_changed() {
    let before = "e5207581, saved position 3fd8f5a9";
    let old = |stage: &str| comment(&[part(stage, before, "21,300,000", "4,413", "")]);
    // Early was played from here last. Late never was: its newest comment is of the old position.
    let comments = [comment(&[early("21,300,000")]), old("early"), old("late")];
    let late = part("late", HERE, "21,300,000", "4,413", "");
    let parts = [("early", early("21,300,000")), ("late", late)];
    let parts: Vec<(&str, &str)> = parts.iter().map(|(s, p)| (*s, p.as_str())).collect();
    let text = head(&parts, &comments);
    assert!(text.contains("earlier comment (late): do not"), "{text}");
    let first = head(&parts, &[]);
    assert!(first.starts_with("Instructions per tick"), "{first}");
}

#[test]
fn a_comment_that_names_no_saved_position_is_unknown_and_never_taken_for_the_same() {
    let unnamed = part("early", "e5207581", "21,300,000", "4,413", "");
    assert_eq!(costs(&unnamed).expect("costs").start.position, None);
    let comments = vec![comment(std::slice::from_ref(&unnamed)); 9];
    // Neither a named position nor another unknown one is the same as an unknown one.
    for (now, name) in [(early("21,300,000"), "ed315617"), (unnamed, "unknown")] {
        let text = head(&[("early", &now)], &comments);
        assert!(
            text.starts_with(
                "Whether the saved position changed since the newest earlier comment is \
                 **unknown** (early): one of the two does not name its position"
            ),
            "{text}"
        );
        assert!(!text.contains("position changed**"), "{text}");
        assert!(
            text.contains(&format!(
                "too new to compare (0 games on map e5207581, saved position {name} at this size"
            )),
            "{text}"
        );
    }
}

#[test]
fn the_same_dev_report_on_three_merged_prs_counts_as_one_game() {
    let a = "<!-- aoe-dev-batch abc -->\nfirst".to_owned();
    let b = "<!-- aoe-dev-batch def -->\nsecond".to_owned();
    let older = comment(&[early("21,300,000")]);
    let mut history = vec![a.clone(), b.clone(), a.clone(), a.clone(), older.clone()];
    super::unique_batches(&mut history);
    assert_eq!(history, [a, b, older]);
}
