use super::super::super::Outcome;
use super::super::staged::Staged;
use super::faults;

fn outcome(section: &str, fault: Option<&str>) -> Outcome {
    Outcome {
        ran: true,
        section: section.to_owned(),
        fault: fault.map(str::to_owned),
        ..Outcome::default()
    }
}

#[test]
fn a_stage_fault_or_a_missing_outcome_fails_the_join_and_a_moved_number_does_not() {
    let outcomes = vec![
        ("early".to_owned(), Some(outcome("moved", None))),
        (
            "middle".to_owned(),
            Some(outcome("", Some("two runs differ"))),
        ),
        ("late".to_owned(), None),
    ];
    assert_eq!(
        faults(&outcomes),
        [
            "middle: two runs differ",
            "late: the stage job left no outcome"
        ]
    );
}

#[test]
fn a_stage_is_keyed_by_its_map_scenario_and_list_and_a_missing_list_is_unavailable() {
    let directory = tempfile::tempdir().expect("directory");
    let list = r#"{"place":"zagros","package_hash":"aaaa","commit":"c","stage":"middle","tick":72000,
        "list":{"version":1,"tick":72000,"players":[],"buildings":[],"units":[]}}"#;
    std::fs::write(directory.path().join("middle.json"), list).expect("list");
    let stage = Staged::read(directory.path(), "middle").expect("the list");
    assert_eq!(stage.scenario, "stage-middle");
    assert_eq!(stage.map_hash, "aaaa");
    let key = stage.keyed_map();
    assert!(
        key.starts_with("aaaa/stage-middle/") && key.len() > 30,
        "{key}"
    );
    std::fs::write(
        directory.path().join("middle.json"),
        list.replace("72000", "72001"),
    )
    .expect("another night");
    let other = Staged::read(directory.path(), "middle").expect("the list");
    assert_ne!(
        other.keyed_map(),
        key,
        "another night's list is another game"
    );
    let missing = Staged::read(directory.path(), "late").expect_err("no list");
    assert!(missing.contains("no list of the late stage"), "{missing}");
}
