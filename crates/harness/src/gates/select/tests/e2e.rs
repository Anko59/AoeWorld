//! The e2e tiers (`gates/e2e-tiers.json`): the pin that keeps the data in step with the specs on
//! disk, and what a pull request runs for each kind of change.
use super::*;
use crate::gates::select::{E2eScope, E2eTier, e2e::Tiers, rules::any};

fn tiers() -> Tiers {
    rules().e2e
}

fn e2e(items: &[&str]) -> (E2eTier, u32, Vec<String>) {
    let scope = pull_request(items).scopes.e2e;
    (scope.tier, scope.count, scope.specs)
}

/// A small data set over three specs, for the rules that do not depend on the committed data.
fn small() -> Tiers {
    let mut tiers = Tiers::parse(
        br#"{
            "version": 1,
            "shards": { "min": 2, "full": 4, "target_seconds": 600 },
            "client_paths": ["crates/client/**", "browser/**", "web/**"],
            "areas": [
                { "paths": ["crates/client/**/tests/**"], "specs": [] },
                { "paths": ["crates/client/src/village/**"], "specs": ["tests/village/**"] },
                { "paths": ["browser/tests/camera/**"], "specs": ["tests/camera/**"] }
            ],
            "pull_request": ["tests/play.spec.ts"],
            "post_merge": ["tests/village/units.play.spec.ts", "tests/camera/hooks.play.spec.ts"]
        }"#,
    )
    .expect("small tiers");
    tiers.on_disk = [
        "tests/play.spec.ts",
        "tests/village/units.play.spec.ts",
        "tests/camera/hooks.play.spec.ts",
    ]
    .map(str::to_owned)
    .into();
    tiers.seconds = [
        ("tests/play.spec.ts", 100),
        ("tests/village/units.play.spec.ts", 1200),
        ("tests/camera/hooks.play.spec.ts", 300),
    ]
    .map(|(spec, seconds)| (spec.to_owned(), seconds))
    .into();
    tiers
}

fn decide_small(items: &[&str]) -> (E2eTier, u32, Vec<String>, String) {
    let (scope, note) = small().decide(&paths(items), false);
    (scope.tier, scope.count, scope.specs, note)
}

#[test]
fn the_nightly_film_is_checked_by_node_and_is_no_input_to_playwright() {
    use super::super::decide::BrowserScope;
    let film = "browser/night/game/shoot.mjs";
    let server = "crates/server/src/lib.rs";
    let decision = pull_request(&[film]);
    assert!(decision.jobs["browser"] && !decision.jobs["e2e"]);
    assert_eq!(decision.scopes.browser, BrowserScope::Check);
    assert_eq!(e2e(&[film, server]), e2e(&[server]));
    let mixed = pull_request(&[film, "crates/client/src/lib.rs"]);
    assert!(mixed.jobs["e2e"]);
    assert_eq!(mixed.scopes.browser, BrowserScope::Full);

    // Revisit this rule if any browser test starts using night/ scripts.
    let imports = Command::new("git")
        .current_dir(root())
        .args([
            "grep",
            "-nE",
            "(^|[^[:alnum:]_])night/",
            "--",
            "browser/tests",
            "browser/*.ts",
            "web",
            "crates/client",
            "crates/rendering",
        ])
        .output()
        .expect("git grep");
    assert_eq!(
        imports.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&imports.stdout)
    );
}

#[test]
fn every_spec_file_on_disk_has_exactly_one_tier_and_every_listed_path_exists() {
    let problems = crate::gates::pins::e2e_tiers(&root()).expect("pin");
    assert!(
        problems.is_empty(),
        "gates/e2e-tiers.json and browser/tests disagree:\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_pin_says_what_to_edit_for_a_spec_added_removed_or_listed_twice() {
    let mut tiers = small();
    tiers.on_disk.insert("tests/new.spec.ts".into());
    tiers.on_disk.remove("tests/play.spec.ts");
    tiers
        .post_merge
        .push("tests/village/units.play.spec.ts".into());
    let problems = tiers.disk_problems().join("\n");
    assert!(
        problems.contains("browser/tests/new.spec.ts has no e2e tier: add \"tests/new.spec.ts\"")
    );
    assert!(
        problems.contains(
            "lists \"tests/play.spec.ts\", but browser/tests/play.spec.ts does not exist"
        )
    );
    assert!(problems.contains("keep one entry for \"tests/village/units.play.spec.ts\""));
    assert!(small().disk_problems().is_empty());
}

#[test]
fn a_change_with_no_client_code_runs_the_tier_on_the_small_shard_count() {
    for path in [
        "crates/simulation/src/lib.rs",
        "crates/server/src/lib.rs",
        "crates/protocol/src/lib.rs",
    ] {
        let (tier, count, specs) = e2e(&[path]);
        assert_eq!(tier, E2eTier::PullRequest, "{path}");
        assert_eq!(count, tiers().shards.min, "{path}");
        assert!(
            count <= 2,
            "{path}: a change with no client code uses at most two shards"
        );
        assert_eq!(specs.len(), tiers().pull_request.len(), "{path}");
    }
    let (tier, count, specs, note) = decide_small(&["crates/simulation/src/lib.rs"]);
    assert_eq!(
        (tier, count, specs),
        (
            E2eTier::PullRequest,
            2,
            vec!["tests/play.spec.ts".to_owned()]
        )
    );
    assert!(note.contains("1 of 3 spec files on 2 shards"), "{note}");
    assert!(
        note.contains("the other 2 run on the push to dev"),
        "{note}"
    );
}

#[test]
fn the_pull_request_tier_fits_the_smallest_split() {
    let tiers = tiers();
    let seconds: u64 = tiers
        .pull_request
        .iter()
        .map(|spec| tiers.seconds[spec])
        .sum();
    let room = u64::from(tiers.shards.min) * tiers.shards.target_seconds;
    assert_eq!(room, 1200);
    let mut expected = tiers.pull_request.clone();
    expected.sort();
    assert_eq!(e2e(&["crates/server/src/lib.rs"]).2, expected);
    assert!(
        seconds <= room,
        "the tier holds {seconds} s of Playwright, more than {} shards of {} s: move specs to post_merge",
        tiers.shards.min,
        tiers.shards.target_seconds
    );
}

#[test]
fn a_client_change_adds_the_specs_of_its_area_and_the_shard_count_follows_their_weight() {
    let (tier, count, specs, note) = decide_small(&["crates/client/src/village/steward/panel.rs"]);
    // 100 s of tier + 1200 s of the village area: three shards of 600 s at most.
    assert_eq!((tier, count), (E2eTier::PullRequest, 3));
    assert_eq!(
        specs,
        ["tests/play.spec.ts", "tests/village/units.play.spec.ts"]
    );
    assert!(note.contains("1 of the areas it touches"), "{note}");
    // A helper of a spec directory maps to that directory's area.
    let (_, _, specs, _) = decide_small(&["browser/tests/camera/helper.ts"]);
    assert_eq!(
        specs,
        ["tests/camera/hooks.play.spec.ts", "tests/play.spec.ts"]
    );
}

#[test]
fn a_path_that_cannot_change_what_a_spec_shows_adds_nothing_and_a_huge_split_stops_at_full() {
    let (tier, count, specs, _) = decide_small(&["crates/client/src/village/tests/orders.rs"]);
    assert_eq!(
        (tier, count, specs),
        (
            E2eTier::PullRequest,
            2,
            vec!["tests/play.spec.ts".to_owned()]
        )
    );
    let mut heavy = small();
    heavy
        .seconds
        .insert("tests/village/units.play.spec.ts".into(), 100_000);
    let (scope, _) = heavy.decide(&paths(&["crates/client/src/village/x.rs"]), false);
    assert_eq!(scope.count, 4);
}

#[test]
fn a_client_path_no_area_covers_runs_every_spec() {
    let (tier, count, specs, note) = decide_small(&["crates/client/src/lib.rs"]);
    assert_eq!((tier, count, specs.len()), (E2eTier::Full, 4, 0));
    assert!(
        note.contains("crates/client/src/lib.rs is in no area"),
        "{note}"
    );
    assert!(note.starts_with("every spec runs on 4 shards"), "{note}");
}

#[test]
fn a_spec_the_pull_request_adds_or_changes_runs_whatever_its_tier() {
    let (tier, count, specs, note) = decide_small(&["browser/tests/camera/hooks.play.spec.ts"]);
    assert_eq!((tier, count), (E2eTier::PullRequest, 2));
    assert_eq!(
        specs,
        ["tests/camera/hooks.play.spec.ts", "tests/play.spec.ts"]
    );
    assert!(note.contains("1 changed by the pull request"), "{note}");
    // A spec that no tier lists yet (it was just added) still runs; a deleted one is not run.
    let mut fresh = small();
    fresh.on_disk.insert("tests/new.spec.ts".into());
    let changed = paths(&["browser/tests/new.spec.ts", "browser/tests/gone.spec.ts"]);
    let (scope, _) = fresh.decide(&changed, false);
    assert_eq!(scope.specs, ["tests/new.spec.ts", "tests/play.spec.ts"]);
}

#[test]
fn everything_selected_runs_every_spec_on_four_shards() {
    let full = tiers().shards.full;
    assert_eq!(full, 4);
    for items in [&["gates/e2e-tiers.json"][..], &[]] {
        let (tier, count, specs) = e2e(items);
        assert_eq!(
            (tier, count, specs.len()),
            (E2eTier::Full, full, 0),
            "{items:?}"
        );
        assert!(
            pull_request(items).reasons["e2e"].contains("every spec runs on 4 shards"),
            "{items:?}"
        );
    }
    let push = decide_for(Cadence::Ci, &[]).scopes.e2e;
    assert_eq!(
        (push.tier, push.count, push.shards),
        (E2eTier::Full, 4, vec![1, 2, 3, 4])
    );
}

#[test]
fn a_pull_request_that_runs_no_e2e_job_says_full_and_prints_no_tier() {
    let docs = pull_request(&["docs/new-guide.md"]);
    assert!(!docs.jobs["e2e"]);
    assert_eq!(docs.scopes.e2e.tier, E2eTier::Full);
    assert_eq!(docs.scopes.line(), None);
    let bump = pull_request(&["Cargo.lock"]);
    assert_eq!(bump.scopes.e2e.tier, E2eTier::Full);
}

#[test]
fn the_summary_and_the_reason_name_the_tier_and_where_the_rest_runs() {
    let decision = pull_request(&["crates/simulation/src/lib.rs"]);
    let line = decision.scopes.line().expect("a narrowed scope prints");
    assert!(line.contains("e2e: the pull-request tier"), "{line}");
    assert!(
        line.contains("the other specs run on the push to dev"),
        "{line}"
    );
    let reason = &decision.reasons["e2e"];
    assert!(reason.contains("the pull-request tier runs"), "{reason}");
    assert!(reason.contains("run on the push to dev"), "{reason}");
}

#[test]
fn the_scope_travels_in_the_manifest_as_json_the_workflow_and_the_harness_read() {
    let scope = pull_request(&["crates/simulation/src/lib.rs"]).scopes.e2e;
    let (split, _) = small().decide(&paths(&["crates/simulation/src/lib.rs"]), false);
    for (scope, shards) in [(scope, vec![1]), (split, vec![1, 2])] {
        let json = serde_json::to_value(&scope).unwrap();
        assert_eq!(json["tier"], "pull-request");
        assert_eq!(json["count"], shards.len());
        assert_eq!(json["shards"], serde_json::json!(shards));
        assert!(json["specs"].as_array().is_some_and(|s| !s.is_empty()));
        let back: E2eScope = serde_json::from_value(json).unwrap();
        assert_eq!(back, scope);
    }
}

#[test]
fn the_tier_file_rejects_a_bad_shard_count_a_bad_glob_and_an_unknown_field() {
    let text = std::fs::read_to_string(root().join("gates/e2e-tiers.json")).expect("tiers");
    Tiers::parse(text.as_bytes()).expect("committed tiers");
    let zero = text.replace("\"full\": 4", "\"full\": 0");
    assert!(
        Tiers::parse(zero.as_bytes())
            .unwrap_err()
            .to_string()
            .contains("shards.full")
    );
    let glob = text.replace("\"crates/client/**\"", "\"crates/client/{x}\"");
    assert!(
        Tiers::parse(glob.as_bytes())
            .unwrap_err()
            .to_string()
            .contains("invalid glob")
    );
    let extra = text.replacen("\"version\": 1,", "\"version\": 1, \"tier\": 1,", 1);
    assert!(Tiers::parse(extra.as_bytes()).is_err());
}

#[test]
fn the_fingerprint_changes_with_the_tiers() {
    let before = rules().fingerprint().unwrap();
    let mut changed = rules();
    changed.e2e.pull_request.pop();
    assert_ne!(before, changed.fingerprint().unwrap());
}

#[test]
fn a_helper_that_most_specs_import_runs_most_of_the_suite_on_every_shard() {
    for path in [
        "browser/tests/village/fixtures/resources.ts",
        "browser/tests/game-assets.ts",
    ] {
        let (tier, count, specs) = e2e(&[path]);
        assert_eq!((tier, count), (E2eTier::PullRequest, 4), "{path}");
        assert!(specs.len() > 40, "{path}: {}", specs.len());
    }
    // The wire goldens are read by Rust protocol tests, not by a spec.
    let (tier, _, specs) = e2e(&["browser/tests/wire/combat.ts"]);
    assert_eq!(
        (tier, specs.len()),
        (E2eTier::PullRequest, tiers().pull_request.len())
    );
}

#[test]
fn a_change_of_the_tiers_runs_every_spec_but_not_every_job() {
    let selection = pull_request(&["gates/e2e-tiers.json"]);
    assert!(
        selection.reasons["e2e"]
            .contains("every spec runs on 4 shards: gates/e2e-tiers.json changed"),
        "{:?}",
        selection.reasons
    );
    assert!(
        selection.reasons["game-score"].starts_with("skipped"),
        "{:?}",
        selection.reasons
    );
}

#[test]
fn a_change_of_the_benchmark_rows_runs_the_game_job_and_the_harness_tests_only() {
    let selection = pull_request(&["gates/benchmark/rows.json"]);
    assert!(
        selection.reasons["game-score"].starts_with("runs"),
        "{:?}",
        selection.reasons
    );
    assert!(
        selection.reasons["e2e"].starts_with("skipped"),
        "{:?}",
        selection.reasons
    );
}

#[test]
fn a_helper_runs_the_specs_that_import_it_and_an_orphan_helper_runs_every_spec() {
    let (tier, _, specs) = e2e(&["browser/tests/camera/alerts/battle.ts"]);
    assert_eq!(tier, E2eTier::PullRequest);
    assert!(specs.iter().any(|s| s.starts_with("tests/camera/alerts/")));
    assert!(
        !specs
            .iter()
            .any(|s| s.starts_with("tests/village/fishing/"))
    );
    // browser/tests/landscape/contact-proof.ts is imported by no spec.
    let (tier, count, specs) = e2e(&["browser/tests/landscape/contact-proof.ts"]);
    assert_eq!((tier, count, specs.len()), (E2eTier::Full, 4, 0));
}

#[test]
fn the_import_graph_follows_relative_specifiers_through_helpers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let tests = dir.path().join("tests/a");
    std::fs::create_dir_all(&tests).expect("dirs");
    for (name, text) in [
        ("tests/a/one.spec.ts", "import { x } from './helper.js';\n"),
        (
            "tests/a/helper.ts",
            "import type { Y } from \"../shared\";\n",
        ),
        ("tests/shared.ts", "export const y = 1;\n"),
        ("tests/other.spec.ts", "import { z } from '../server.js';\n"),
    ] {
        std::fs::write(dir.path().join(name), text).expect("write");
    }
    let importers = crate::gates::select::imports::load(dir.path()).expect("graph");
    let reached = crate::gates::select::imports::specs_reaching(&importers, "tests/shared.ts");
    assert_eq!(reached, ["tests/a/one.spec.ts".to_owned()].into());
}

#[test]
fn a_map_scene_module_runs_its_rendering_specs_and_not_the_village_ones() {
    let (tier, _, specs) = e2e(&["crates/client/src/playground_map/cache.rs"]);
    assert_eq!(tier, E2eTier::PullRequest);
    assert!(specs.iter().any(|s| s.starts_with("tests/landscape/")));
    // Of the village specs only those every pull request runs. The shard count says nothing here: it
    // follows the measured weights of the rendering specs.
    let always = tiers().pull_request;
    let extra: Vec<_> = specs
        .iter()
        .filter(|s| s.starts_with("tests/village/") && !always.contains(*s))
        .collect();
    assert!(extra.is_empty(), "{extra:?}");
    let (tier, _, specs) = e2e(&["crates/client/src/playground_map/scene/units.rs"]);
    assert_eq!(tier, E2eTier::PullRequest);
    assert!(
        specs
            .iter()
            .any(|s| s.starts_with("tests/village/military/"))
    );
    assert!(
        !specs
            .iter()
            .any(|s| s.starts_with("tests/village/fishing/"))
    );
    // The shared status helper and the crate root stay in the whole suite.
    for path in [
        "crates/client/src/lib.rs",
        "crates/client/src/playground_map/ui.rs",
        "web/index.html",
    ] {
        assert_eq!(e2e(&[path]).0, E2eTier::Full, "{path}");
    }
}

/// #2616 moved the starting town and merged without the camera test it broke. Two other server
/// paths had an area that never ran, because `client_paths` did not name them.
#[test]
fn a_server_or_map_path_with_an_area_runs_its_specs() {
    let hooks = "tests/camera/hooks.play.spec.ts";
    for (path, spec) in [
        ("crates/server/src/gameplay_match/seats.rs", hooks),
        ("crates/server/src/gameplay_match/seats/land.rs", hooks),
        (
            "crates/server/src/gameplay_match/construction/mod.rs",
            hooks,
        ),
        ("crates/map/src/terrain.rs", hooks),
        ("crates/map/src/terrain/landscape/patches.rs", hooks),
        (
            "crates/server/src/gameplay_match/admin/summary.rs",
            "tests/tooling/admin-summary.play.spec.ts",
        ),
        (
            "crates/server/src/gameplay_transport/client_stop.rs",
            "tests/rendering/recovery/device.play.spec.ts",
        ),
    ] {
        assert!(root().join(path).is_file(), "{path} does not exist");
        assert!(!tiers().pull_request.iter().any(|s| s == spec), "{spec}");
        let (tier, count, specs) = e2e(&[path]);
        assert_eq!((tier, count), (E2eTier::PullRequest, 2), "{path}");
        assert!(specs.iter().any(|s| s == spec), "{path} runs {spec}");
    }
}

#[test]
fn every_path_of_an_area_is_a_client_path() {
    let tiers = tiers();
    for path in tiers.areas.iter().flat_map(|area| &area.paths) {
        let sample = path.replace("**", "a").replace('*', "a");
        assert!(
            any(&tiers.client_paths, &sample),
            "{path} is in an area of gates/e2e-tiers.json but not in `client_paths`, so it selects nothing: add it there"
        );
    }
}
