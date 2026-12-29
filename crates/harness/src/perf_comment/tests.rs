use super::*;

mod browser;

#[test]
fn performance_runs_and_reports_only_on_dev_without_a_pr_writer() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let ci = fs::read_to_string(root.join("ci.yml")).unwrap();
    let bumps = fs::read_to_string(root.join("bumps.yml")).unwrap();
    assert!(ci.contains(
        "$GITHUB_EVENT_NAME != pull_request && $GITHUB_REF == refs/heads/dev ]]; then perf=true"
    ));
    assert_eq!(ci.matches("needs.filter.outputs.perf == 'true'").count(), 3);
    assert!(ci.contains("matches_filter(\"perf\")"));
    assert!(ci.contains("make perf-summary") && !ci.contains("pull-requests: write"));
    assert!(bumps.contains("make bump-sweep") && !bumps.contains("make perf-"));
    for workflow in [ci, bumps] {
        assert!(!workflow.contains("perf-comment") && !workflow.contains("dev-scores-"));
    }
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
    assert!(comment.starts_with(render::HEADER));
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
