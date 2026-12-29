mod metrics;
use super::{description, git};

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
