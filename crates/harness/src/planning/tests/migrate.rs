use crate::planning::migrate::{area_rows, main_file, report};
use std::collections::BTreeMap;

const AREA: &str = "# Roadmap: AI\n\n| item | asked | status | evidence | next step |\n| --- | --- | --- | --- | --- |\n| Civilisation-aware AI | 11-30 | PARTIAL | #1283 started | Finish on `ai/civ-aware` |\n| Done thing | 11-01 | DONE (#1) | #1 | - |\n| Strong AIs | 11-02 | PLANNED | owner | later |\n";

#[test]
fn open_rows_of_an_area_file_become_stories_under_its_goal() {
    let rows = area_rows("ai", AREA);
    assert_eq!(rows.len(), 2, "the DONE row stays in git history");
    assert_eq!(rows[0].title, "Civilisation-aware AI");
    assert_eq!((rows[0].status, rows[0].area.as_str()), ("Todo", "ai"));
    assert_eq!(rows[0].branch.as_deref(), Some("ai/civ-aware"));
    assert_eq!(rows[0].goal, "AI opponents worth playing");
    assert_eq!(rows[1].status, "Backlog");
    assert!(rows[0].origin.starts_with("docs/roadmap/ai.md:"));
}

const MAIN: &str = "# Roadmap\n\n## How to read and keep it\n\n- rules\n\n## Decisions blocking the 2M-unit target (owner to decide)\n\n1. **Unseen-unit fidelity: decided 11-25.** Done.\n2. **Movement architecture past 500k.** Never decided.\n\n## Owner playtest 12-03: priorities\n\n### Rendering and view\n\n1. **Occlusion broken** PARTLY DONE (#1343). \"often take top\n   of the stack\"\n2. **Click target** DONE (#1368).\n\n### Movement, combat and economy\n\n3. **Engagement drops in cramped places** IN FLIGHT (`combat/elephant-buildings`).\n\n## Merges since 2026-11-26 17:00\n\n- #1 merged\n";

#[test]
fn playtest_items_and_open_decisions_become_stories_and_journals_are_left_out() {
    let (stories, left) = main_file(MAIN);
    let titles: Vec<&str> = stories.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Movement architecture past 500k",
            "Occlusion broken",
            "Engagement drops in cramped places"
        ]
    );
    let occlusion = &stories[1];
    assert_eq!((occlusion.status, occlusion.source), ("Todo", "playtest"));
    assert_eq!(occlusion.milestone.as_deref(), Some("Playtest 12-03"));
    assert_eq!(occlusion.goal, "An interface the owner can play with");
    assert!(
        occlusion.words.contains("of the stack"),
        "continuation lines are kept: {}",
        occlusion.words
    );
    let fight = &stories[2];
    assert_eq!(
        (fight.status, fight.branch.as_deref()),
        ("In progress", Some("combat/elephant-buildings"))
    );
    assert_eq!(fight.goal, "Gameplay and content of AoE2 DE");
    assert_eq!(
        stories[0].goal,
        "R1 and beyond: real time on the owner's games"
    );
    let sections: Vec<&str> = left.iter().map(|l| l.section.as_str()).collect();
    assert_eq!(
        sections,
        ["How to read and keep it", "Merges since 2026-11-26 17:00"]
    );
}

#[test]
fn the_report_says_nothing_was_created_and_what_each_label_becomes() {
    let (stories, left) = main_file(MAIN);
    let labels = BTreeMap::from([("area:e2e".to_owned(), 37), ("agent-found".to_owned(), 57)]);
    let text = report(&stories, &left, &labels, 115);
    assert!(text.contains("Nothing was created. 3 stories"), "{text}");
    assert!(
        text.contains("| `area:e2e` | 37 | Area ci, and the label stays"),
        "{text}"
    );
    assert!(text.contains("| `priority:medium` | 0 | Priority P2"));
    assert!(text.contains("Other labels stay as they are: `agent-found` (57)."));
}

const LATER: &str = "# Roadmap\n\n## Decisions blocking the 2M-unit target (owner to decide)\n\n4. **Memory per unit: target set 11-25.** 4 KB per unit.\n\n## Owner playtest 12-02: priorities\n\n### Interface\n\n2. **Game setup screen.** \"Too small\". The menu is ugly. IN FLIGHT\n   (`ui/playtest-1202-setup`).\n3. **Old ask.** Reported again; DONE (#9).\n7. Building selection ring \"much smaller than before. Much smaller\" (#1242 regression).\n8. Relics too big. `gameplay/playtest-1202` reduces it; PARTLY DONE.\n  - nested note, part of item 8\n- Vassal sliders DONE (#1190): three sliders.\n\n### Gameplay (IN FLIGHT, `gameplay/playtest-1202`)\n\n9. Starting sheep spawn next to the Town Center.\n\n## How to read and keep it\n\n- rules\n";

#[test]
fn status_words_anywhere_in_the_item_and_unbolded_items_count() {
    let (stories, _) = main_file(LATER);
    let titles: Vec<&str> = stories.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Game setup screen",
            "Building selection ring \"much smaller than before. Much smaller\" (#1242 regression)",
            "Relics too big",
            "Starting sheep spawn next to the Town Center"
        ],
        "a target set is settled, DONE later in the text closes, nested bullets and left-out sections are not items"
    );
    assert_eq!(stories[0].status, "In progress");
    assert_eq!(stories[0].branch.as_deref(), Some("ui/playtest-1202-setup"));
    assert_eq!(stories[1].status, "Backlog");
    assert_eq!(stories[2].status, "Todo");
    assert_eq!(
        (stories[3].status, stories[3].branch.as_deref()),
        ("In progress", Some("gameplay/playtest-1202")),
        "an item with no status of its own takes its heading's"
    );
}

#[test]
fn the_report_counts_only_real_goals() {
    let text = "# Roadmap\n\n## Owner playtest 12-02: priorities\n\n### Odd heading\n\n1. **Unplaced thing.**\n\n### Interface\n\n2. **Placed thing.**\n";
    let (stories, left) = main_file(text);
    let report = report(&stories, &left, &BTreeMap::new(), 0);
    assert!(
        report.contains("2 stories under 1 goals (1 for the orchestrator to place)"),
        "{report}"
    );
}
