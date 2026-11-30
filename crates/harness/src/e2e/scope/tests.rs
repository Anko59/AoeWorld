use super::{check, file_of, narrow};
use crate::{
    e2e::shard::Shard,
    gates::select::{E2eScope, E2eTier},
};

fn scope(tier: E2eTier, count: u32, specs: &[&str]) -> E2eScope {
    serde_json::from_value(serde_json::json!({
        "tier": tier,
        "count": count,
        "shards": (1..=count).collect::<Vec<_>>(),
        "specs": specs,
    }))
    .unwrap()
}

fn tests() -> Vec<String> {
    [
        "[webgpu] › play.spec.ts › renders",
        "[browser-defaults] › play.spec.ts › renders",
        "[webgpu] › village/fishing/fishing.play.spec.ts › fishes",
        "[webgpu] › camera/hooks.play.spec.ts › parses",
    ]
    .map(str::to_owned)
    .into()
}

#[test]
fn a_test_name_carries_its_file_after_the_project() {
    assert_eq!(
        file_of("[webgpu] › a/b.spec.ts › t › u"),
        Some("a/b.spec.ts")
    );
    assert_eq!(file_of("no separator"), None);
}

#[test]
fn a_narrowed_scope_keeps_every_project_of_its_spec_files_and_nothing_else() {
    let narrowed = scope(
        E2eTier::PullRequest,
        2,
        &["tests/play.spec.ts", "tests/camera/hooks.play.spec.ts"],
    );
    let kept = narrow(&narrowed, tests()).unwrap();
    assert_eq!(
        kept,
        [
            "[webgpu] › play.spec.ts › renders",
            "[browser-defaults] › play.spec.ts › renders",
            "[webgpu] › camera/hooks.play.spec.ts › parses",
        ]
    );
}

#[test]
fn the_full_scope_keeps_every_test() {
    assert_eq!(
        narrow(&scope(E2eTier::Full, 4, &[]), tests()).unwrap(),
        tests()
    );
}

#[test]
fn a_spec_file_with_no_test_is_an_error_that_names_it() {
    let missing = scope(
        E2eTier::PullRequest,
        2,
        &["tests/play.spec.ts", "tests/gone.spec.ts"],
    );
    let error = narrow(&missing, tests()).unwrap_err();
    assert!(error.contains("tests/gone.spec.ts"), "{error}");
}

#[test]
fn the_scope_must_match_the_shard_count_and_not_the_filter() {
    let narrowed = scope(E2eTier::PullRequest, 2, &["tests/play.spec.ts"]);
    let shard = |text: &str| Some(Shard::parse(text).unwrap());
    assert!(check(Some(&narrowed), &[], shard("1/2")).is_ok());
    assert!(
        check(Some(&narrowed), &[], shard("1/4"))
            .unwrap_err()
            .contains("disagree")
    );
    assert!(check(Some(&narrowed), &[], None).is_err());
    assert!(check(Some(&narrowed), &["tests/a.spec.ts".into()], shard("1/2")).is_err());
    assert!(check(Some(&scope(E2eTier::Full, 4, &[])), &[], None).is_ok());
    assert!(check(None, &[], None).is_ok());
}
