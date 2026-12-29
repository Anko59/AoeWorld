use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A filter must select one test in a crate built by that tier. Read each
/// source once, including crates outside the tier to catch duplicate names.
#[test]
fn every_tier_member_has_one_owner_in_its_build() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut tests = Vec::new();
    for entry in fs::read_dir(&crates).unwrap() {
        collect_tests(&entry.unwrap().path().join("src"), &mut tests);
    }
    for (names, packages) in [
        (SOURCE_QUALIFICATION, SOURCE_QUALIFICATION_PACKAGES),
        (EXHAUSTIVE, EXHAUSTIVE_PACKAGES),
    ] {
        for name in names {
            let (module, function) = name.rsplit_once("::").unwrap();
            let module = PathBuf::from(module.replace("::", "/"));
            let files = [module.with_extension("rs"), module.join("mod.rs")];
            let mut owners = tests.iter().filter_map(|(path, found)| {
                if found != function {
                    return None;
                }
                let mut relative = path.strip_prefix(&crates).unwrap().iter();
                let owner = relative.next().unwrap();
                // Exhaustive fixtures use #[path] aliases, so their function
                // names must be unique across the workspace.
                let source = relative.as_path().strip_prefix("src").unwrap();
                (names == EXHAUSTIVE || files.iter().any(|file| file == source)).then_some(owner)
            });
            let owner = owners.next().unwrap_or_else(|| panic!("missing {name}"));
            assert!(owners.next().is_none(), "multiple owners of {name}");
            assert!(
                packages
                    .iter()
                    .any(|p| owner == p.strip_prefix("aoe-").unwrap()),
                "{name} in {owner:?} is outside {packages:?}"
            );
        }
    }
}

fn collect_tests(dir: &Path, tests: &mut Vec<(PathBuf, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_tests(&path, tests);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = fs::read_to_string(&path).unwrap();
            let mut marked = false;
            for line in source.lines().map(str::trim) {
                if line.starts_with("#[") || line.starts_with("///") {
                    marked |= line == "#[test]" || line.starts_with("#[tokio::test");
                    continue;
                }
                if marked
                    && let Some(rest) = line
                        .strip_prefix("async ")
                        .unwrap_or(line)
                        .strip_prefix("fn ")
                    && let Some((function, _)) = rest.split_once('(')
                {
                    tests.push((path.clone(), function.to_owned()));
                }
                marked = false;
            }
        }
    }
}

#[test]
fn the_tiers_are_disjoint_and_each_list_has_no_duplicates() {
    for list in [SOURCE_QUALIFICATION, EXHAUSTIVE] {
        let mut sorted = list.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), list.len());
    }
    assert!(
        EXHAUSTIVE
            .iter()
            .all(|name| !SOURCE_QUALIFICATION.contains(name))
    );
    assert_eq!(
        exclude(),
        format!("not ({} | {})", include(), include_exhaustive())
    );
    assert_eq!(
        include_exhaustive().matches("test(=").count(),
        EXHAUSTIVE.len()
    );
    assert_eq!(
        include().matches("test(=").count(),
        SOURCE_QUALIFICATION.len()
    );
}

#[test]
fn coverage_runs_what_test_unit_runs_minus_benchmark_and_timing_tests() {
    let coverage = super::coverage();
    // Every post-merge tier test is excluded, as in `make test-unit`.
    assert!(coverage.contains(&super::include()), "{coverage}");
    assert!(
        coverage.contains(&super::include_exhaustive()),
        "{coverage}"
    );
    assert!(
        coverage.contains("test(/::benchmark::/)") && coverage.contains("test(/::performance::/)")
    );
    assert!(coverage.starts_with("not ("), "{coverage}");
}

/// The two slowest unit-job tests leave pull requests for the tier (#1209): they took 511-516 s
/// and 70-96 s on CI, and the unit job's per-test limit would not fit the tier's slowest member.
#[test]
fn the_two_slowest_unit_tests_run_in_the_tier_not_in_test_unit() {
    for name in [
        "gameplay_match::tests::ai_seats::relics::a_castle_age_rust_ai_builds_a_monastery_and_banks_a_relic_in_skirmish",
        "game_world::tests::scale_hooks::passes::idle::movement_tables_do_not_revisit_all_jobs_in_the_late_game",
    ] {
        assert!(SOURCE_QUALIFICATION.contains(&name), "{name}");
        assert!(exclude().contains(&format!("test(={name})")), "{name}");
    }
}
