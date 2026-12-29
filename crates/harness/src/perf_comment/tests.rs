use super::*;

mod browser;

#[test]
fn edit_only_the_bot_comment_even_if_the_marker_is_quoted_on_page_one() {
    let first = r#"[{"user":{"login":"someone"},"body":"<!-- aoe-perf-comment -->","id":9},{"user":{"login":"github-actions[bot]"},"body":"something else","id":10}]"#;
    assert_eq!(existing(first).unwrap(), None);
    let second = r#"[{"user":{"login":"github-actions[bot]"},"body":"<!-- aoe-perf-comment -->\n## Game performance","id":11}]"#;
    assert_eq!(existing(&format!("{first}\n{second}")).unwrap(), Some(11));
    assert!(existing("not a page").is_err());
}

#[test]
fn the_batch_is_named_and_only_the_merge_suffix_identifies_a_pull_request() {
    assert_eq!(merged("Fix #18 (#30)"), Some(30));
    assert_eq!(merged("Fix (#18) today"), None);
    let outcome = Outcome {
        tick_cost: Some("Instructions per tick +4.0%".to_owned()),
        regressions: vec![crate::game_score::pr::Regression {
            scenario: "stage-late".into(),
            window: "measure".into(),
            number: "arrived".into(),
            percent: -7.0,
        }],
        ..Outcome::default()
    };
    let comment = body(
        "owner/repo",
        7,
        "abc",
        "def",
        &[
            ("early".into(), Some(Outcome::default())),
            ("middle".into(), None),
            ("late".into(), Some(outcome)),
        ],
    );
    assert!(comment.starts_with(MARKER));
    for part in [
        "all merges",
        "/compare/abc...def",
        "/actions/runs/7",
        "No comparable tick count",
        "**middle** · Stage left no outcome",
        "Instructions per tick +4.0%",
        "arrived -7.0%",
    ] {
        assert!(comment.contains(part), "{comment}");
    }
}
