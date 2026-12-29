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
    let stages = Stages::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .as_path(),
    )
    .unwrap();
    let outcomes = stages.stages.iter().map(|stage|{
        let entry = (stage.id != "middle").then(|| crate::game_score::pr::Outcome{
            section:format!("### Real-map games\n\n**Verdict**\n\nInstructions per tick +4.0%\n\n**Every row**\n| {} | 1 → 2 |\n{}", stage.id, "x".repeat(40_000)),
            ..Default::default()
        });
        (stage.id.clone(),entry)
    }).collect();
    let sections = parts(&stages, &outcomes);
    let views: Vec<_> = sections
        .iter()
        .map(|(name, section)| (name.as_str(), section.as_str()))
        .collect();
    let comment = body(
        Batch {
            repo: "owner/repo",
            id: 7,
            base: "abc",
            head: "def",
            prs: &[30, 31],
        },
        &views,
        "recent counts",
        "client rows",
    );
    assert!(comment.starts_with(MARKER));
    for part in [
        "all merges",
        "#30, #31",
        "/compare/abc...def",
        "/actions/runs/7",
        "The middle stage (game tick 72000)",
        "Stage left no outcome",
        "Instructions per tick +4.0%",
        "| late | 1 → 2 |",
        GAME_BEGIN,
        GAME_END,
        "client rows",
        "recent counts",
    ] {
        assert!(comment.contains(part), "missing {part}");
    }
    assert_eq!(comment.matches("**Verdict**").count(), 2);
    assert_eq!(comment.matches("**Every row**").count(), 2);
    assert!(comment.len() > 80_000);
    assert_eq!(
        notes("summary\n game-score: slower <frame> & more units\nfooter"),
        "game-score: slower &lt;frame&gt; &amp; more units"
    );
    assert!(notes("no required line").is_empty());
}

mod client;
