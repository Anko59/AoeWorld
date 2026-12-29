use super::*;

fn context(event: &str, branch: &str) -> Context {
    Context {
        event: event.to_owned(),
        branch: branch.to_owned(),
        ..Context::default()
    }
}

#[test]
fn a_push_is_a_reference_and_can_compare_the_batch_with_the_last_green_push() {
    for branch in ["dev", "main"] {
        let mut push = context("push", branch);
        assert!(push.is_reference(), "{branch}");
        assert_eq!(push.base(None), None, "{branch}");
        push.base_sha = Some("d".repeat(40));
        assert_eq!(push.base(None), push.base_sha);
    }
    assert!(!context("push", "feature").is_reference());
    assert!(!context("workflow_dispatch", "dev").is_reference());
    assert!(!context("pull_request", "dev").is_reference());
}

#[test]
fn a_pull_request_compares_with_its_base_and_a_dispatch_with_dev() {
    let mut pull_request = context("pull_request", "17/merge");
    pull_request.base_sha = Some("c".repeat(40));
    assert_eq!(pull_request.base(None), Some("c".repeat(40)));
    let dispatch = context("workflow_dispatch", "harness/game-score-ci");
    assert_eq!(dispatch.base(None).as_deref(), Some("origin/dev"));
    assert_eq!(
        dispatch.base(Some("origin/main")).as_deref(),
        Some("origin/main"),
        "a flag wins"
    );
    assert_eq!(
        context("push", "dev").base(Some("origin/dev")).as_deref(),
        Some("origin/dev"),
        "so does it on a push"
    );
}

#[test]
fn the_run_is_linked_when_the_workflow_names_it() {
    let mut context = context("push", "dev");
    assert_eq!(context.run_link("o/r"), None);
    context.run_id = Some(42);
    assert_eq!(
        context.run_link("o/r").as_deref(),
        Some("[run 42](https://github.com/o/r/actions/runs/42)")
    );
}

#[test]
fn a_game_not_played_says_so_and_stays_one_block_of_the_comment() {
    let section = unavailable(
        Some("[run 7](https://github.com/o/r/actions/runs/7)"),
        "no cache",
    );
    assert!(section.starts_with(GAME_BEGIN));
    assert!(section.ends_with(&format!("{GAME_END}\n")));
    assert!(section.contains("The real-map games of [run 7]"));
    assert!(section.contains("**not played**"));
    assert!(
        !section.contains("map unavailable"),
        "the list, not the map, is what is missing"
    );
    assert!(section.contains("(no cache)"));
    assert!(
        section.contains("/actions/runs/7"),
        "the other writer finds its run in it"
    );
    let alone = unavailable(None, "no cache");
    assert!(alone.contains("The real-map games: **not played**"));
}

#[test]
fn the_job_summary_lists_functions_for_each_profiled_window() {
    let functions = serde_json::json!([
        {"name": "aoe::place::<A | B>", "file": "crates/map/src/a.rs", "instructions": 250},
    ]);
    let report = serde_json::json!({"scenarios": [{"id": "stage-late", "windows": [
        {"id": "warmup", "cost": {"counted": null}},
        {"id": "measure", "from_tick": 200, "cost": {"counted": {"functions": &functions}}},
        {"id": "drain", "from_tick": 400, "cost": {"counted": {"functions": &functions}}},
    ]}]});

    let text = function_summary(&report);
    assert!(text.contains("stage-late / measure (first tick 201)"));
    assert!(text.contains("stage-late / drain (first tick 401)"));
    assert!(!text.contains("warmup"));
    assert_eq!(text.matches("Instructions per tick").count(), 2);
    assert!(text.contains(
        "| <code>aoe::place::&lt;A &#124; B&gt;</code> | <code>crates/map/src/a.rs</code> | 250 |"
    ));
    assert!(
        function_summary(&serde_json::json!({"scenarios": [{"windows": [
            {"id": "measure", "cost": {"counted": {"per_tick": 30}}}
        ]}]}))
        .is_empty()
    );
}
