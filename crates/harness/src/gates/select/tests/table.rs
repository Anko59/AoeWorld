//! The decision for each kind of change, against the real crate graph: the jobs that
//! run, the jobs that are skipped and the unit-test scope. `docs/ci-selection.md` shows
//! the same table; a change to the graph or to `gates/ci-rules.json` changes a row here.
use super::*;

// Each row spells out the expected result independently of the selector's rule data.
// Borrow the strings from the fixture, including the names in failure messages.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Row<'a> {
    change: &'a str,
    paths: Vec<&'a str>,
    jobs: Vec<&'a str>,
    /// An explicit null means the whole workspace. A missing field is a mistake.
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    unit: Option<BTreeSet<String>>,
    parts: Vec<&'a str>,
    perf_smoke: bool,
}

fn rows() -> Vec<Row<'static>> {
    let rows: Vec<Row<'_>> =
        serde_json::from_str(include_str!("decisions.json")).expect("CI selection cases");
    assert_eq!(rows.len(), 51);
    rows
}

#[test]
fn each_kind_of_change_runs_only_the_jobs_it_can_break() {
    for row in rows() {
        let decision = pull_request(&row.paths);
        assert_eq!(
            running(&decision),
            row.jobs
                .into_iter()
                .chain(["static"])
                .collect::<BTreeSet<_>>(),
            "{}",
            row.change
        );
        let skipped: Vec<_> = decision.jobs.iter().filter(|(_, r)| !**r).collect();
        for (job, _) in skipped {
            assert!(
                decision.reasons[job].starts_with("skipped because"),
                "{}: {job}: {}",
                row.change,
                decision.reasons[job]
            );
        }
        for job in running(&decision) {
            assert!(
                decision.reasons[job].starts_with("runs"),
                "{}: {job}: {}",
                row.change,
                decision.reasons[job]
            );
        }
    }
}

#[test]
fn each_kind_of_change_runs_the_unit_tests_of_the_crates_it_can_break() {
    for row in rows() {
        let decision = pull_request(&row.paths);
        let scope = decision
            .unit
            .selection
            .packages()
            .map(|p| p.into_iter().collect::<BTreeSet<String>>());
        assert_eq!(scope, row.unit, "{}", row.change);
        assert_eq!(decision.unit.perf_smoke, row.perf_smoke, "{}", row.change);
        let parts: Vec<_> = decision.static_parts.iter().map(String::as_str).collect();
        assert_eq!(parts, row.parts, "{}", row.change);
    }
}

#[test]
fn the_reason_names_the_changed_crate_and_the_path() {
    let decision = pull_request(&["crates/simulation/src/lib.rs"]);
    assert_eq!(
        decision.reasons["browser"],
        "runs because aoe-client builds on aoe-simulation, which changed \
         (crates/simulation/src/lib.rs)"
    );
    let decision = pull_request(&["crates/client/src/lib.rs"]);
    assert_eq!(
        decision.reasons["browser"],
        "runs because aoe-client changed (crates/client/src/lib.rs)"
    );
    assert!(decision.reasons["fuzz-smoke"].starts_with("skipped because no changed crate"));
    let decision = pull_request(&["crates/harness/src/perf/network.rs"]);
    assert!(decision.reasons["target-performance"].contains("crates/harness/src/perf/network.rs"));
}

#[test]
fn a_client_change_does_not_reach_the_simulation_but_a_simulation_change_reaches_the_client() {
    let client = pull_request(&["crates/client/src/lib.rs"]);
    let unit = client.unit.selection.packages().expect("a selection");
    assert!(!unit.contains(&"aoe-simulation".to_owned()), "{unit:?}");
    assert!(!client.jobs["fuzz-smoke"]);
    let simulation = pull_request(&["crates/simulation/src/lib.rs"]);
    assert!(
        simulation.jobs["browser"],
        "the client's closure contains the simulation"
    );
}
