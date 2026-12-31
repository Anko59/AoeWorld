mod metrics;
use super::{description, git};

#[test]
fn preview_names_each_effective_closure_once_and_explains_the_override() {
    let body = description(
        "Refs #4\r\nCloses #4\r\nCloses #6\r\ncloses #6\r\nFixes #8\r\nRefs #9",
        vec![4, 5, 9],
    );
    assert_eq!(
        super::closure_notices(&body),
        [
            "Merge closes #5. To keep it open, add a standalone `Refs #5` line to SHIP_BODY.",
            "Merge closes #6. To keep it open, add a standalone `Refs #6` line to SHIP_BODY.",
        ]
    );
    assert!(super::closure_notices(&description("Refs #5", vec![5])).is_empty());
}

#[test]
fn refs_keeps_only_its_issue_open_and_only_explicit_closings_survive() {
    let body = "Closes #12\n  rEfS #12  \nRefs #34 in prose\nCloses #56\nFixes #78\nSee #90";
    assert_eq!(
        description(body, vec![12, 34, 56]),
        "See #12\n  rEfS #12  \nRefs #34 in prose\nCloses #56\nSee #78\nSee #90\n\nCloses #34\n"
    );
    assert_eq!(
        description("Closes #9\nRefs #8", vec![]),
        "Closes #9\nRefs #8\n"
    );
}

#[test]
fn only_a_clean_feature_commit_can_ship() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    git::git(root, &["init", "-q", "-b", "dev"]).unwrap();
    git::git(root, &["config", "user.name", "test"]).unwrap();
    git::git(root, &["config", "user.email", "test@example.com"]).unwrap();
    git::git(root, &["commit", "--allow-empty", "-qm", "test"]).unwrap();
    assert!(git::subject(root).is_err());
    git::git(root, &["switch", "-c", "change"]).unwrap();
    assert_eq!(git::subject(root).unwrap().branch, "change");
    std::fs::write(root.join("dirty"), "x").unwrap();
    assert!(git::subject(root).is_err());
}

mod showcase_browser;

#[test]
fn description_keeps_optional_scores_and_limits_human_sections() {
    let levels = super::levels::Levels::embedded().unwrap();
    let parse = |s: &str| super::describe::Template::parse(s, levels);
    let body = "<!-- level: high -->\n## Why\n#12\n## What\nOne\nTwo\n## For AI\nRefs #12";
    assert!(parse(body).is_ok());
    let keep = description(&format!("Refs #42\r\n{body}"), vec![42, 91]);
    let notes = parse(&keep).unwrap().for_ai;
    assert!(
        notes.contains("Refs #42") && notes.contains("Closes #91") && !notes.contains("Closes #42")
    );
    let score = "game-score: any number";
    assert_eq!(
        parse(&body.replace("Two", &format!("Two\n{score}")))
            .unwrap()
            .game_score,
        [score]
    );
    for bad in [
        body.replace("Two", "Two\nThree"),
        body.replace("#12", "none"),
        body.replace("## For AI", "## Notes"),
    ] {
        assert!(parse(&bad).is_err());
    }
}

mod showcase_security;
#[test]
fn the_watcher_reports_failures_before_the_rest_of_ci_finishes() {
    for conclusion in ["failure", "cancelled", "timed_out"] {
        assert!(super::ci::failed(conclusion));
    }
    for conclusion in ["", "success", "neutral", "skipped"] {
        assert!(!super::ci::failed(conclusion));
    }
}

#[test]
fn large_harness_changes_need_high_and_a_high_video_needs_narration() {
    use super::{
        describe::{Level, level_problems},
        levels::{Change, Levels},
    };
    let levels = Levels::embedded().unwrap();
    let registry =
        crate::gates::registry::Registry::parse(include_bytes!("../../../../gates/registry.json"))
            .unwrap();
    let change = Change::from_parts(
        levels,
        &registry,
        vec![("crates/harness/src/main.rs".into(), 200)],
    );
    let (errors, floor) = level_problems(Level::Medium, levels, &change, None);
    assert_eq!(floor.level, Level::High);
    assert!(!errors.is_empty());
    assert!(
        !level_problems(Level::High, levels, &change, Some(Some((60, false))))
            .0
            .is_empty()
    );
    assert!(
        level_problems(Level::High, levels, &change, Some(Some((60, true))))
            .0
            .is_empty()
    );
}

#[test]
fn uploaded_media_belongs_in_what_without_overwriting_other_edits() {
    let before = "### 🛠️ What\n\nIt works\n\n### ✅ How\n\nEvidence";
    let url = "https://github.com/user-attachments/assets/new";
    let after = format!("{before}\n\n{url}");
    assert_eq!(
        super::describe::place_media(before, &after),
        format!("### 🛠️ What\n\nIt works\n\n{url}\n\n### ✅ How\n\nEvidence")
    );
    let edited = after.replace("It works", "Edited");
    assert_eq!(super::describe::place_media(before, &edited), edited);
    let picture = format!("![wood before after]({url})");
    assert_eq!(
        super::describe::place_media(before, &format!("{before}\n\n{picture}")),
        format!("### 🛠️ What\n\nIt works\n\n{picture}\n\n### ✅ How\n\nEvidence")
    );
}

#[test]
fn screenshots_are_named_by_a_list_of_existing_picture_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    for name in ["a.png", "b.jpg", "c.svg"] {
        std::fs::write(path(name), "x").unwrap();
    }
    let read = |list: String| super::github::pictures(&list);
    assert!(read(String::new()).unwrap().is_empty());
    assert_eq!(
        read(format!("{} {}", path("a.png"), path("b.jpg")))
            .unwrap()
            .len(),
        2
    );
    assert!(read(path("c.svg")).is_err());
    assert!(read(path("missing.png")).is_err());
}

#[test]
fn a_change_of_the_drawing_ships_with_a_film_or_pictures() {
    use super::levels::{Change, Part};
    let change = |path: &str, behaviour| Change {
        lines: 1,
        parts: vec![Part {
            path: path.into(),
            lines: 1,
            suites: Default::default(),
            behaviour,
        }],
        uncommitted: 0,
    };
    let refused = |path, behaviour, media, list| {
        super::github::shows_itself(&change(path, behaviour), media, list).is_err()
    };
    assert!(refused("crates/rendering/src/sprites.wgsl", true, 0, ""));
    assert!(refused("web/interface/panel.css", true, 0, ""));
    assert!(!refused("crates/client/src/web.rs", true, 1, "a.png"));
    assert!(!refused("crates/client/src/web.rs", true, 0, "none"));
    assert!(!refused("crates/rendering/src/tests.rs", false, 0, ""));
    assert!(!refused("crates/simulation/src/lib.rs", true, 0, ""));
    assert!(super::github::pictures("none").unwrap().is_empty());
}
