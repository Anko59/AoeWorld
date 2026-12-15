use super::super::super::Outcome;
use super::super::staged::Staged;
use super::{faults, part, section};
use crate::perf_comment::blocks::{GAME_BEGIN, GAME_END};

fn outcome(section: &str, fault: Option<&str>) -> Outcome {
    Outcome {
        ran: true,
        section: section.to_owned(),
        fault: fault.map(str::to_owned),
        ..Outcome::default()
    }
}

#[test]
fn a_stage_part_is_its_job_section_under_the_stage_heading_without_the_markers() {
    let job = format!("{GAME_BEGIN}\n### Real-map games\n\nThe numbers of early.\n{GAME_END}\n");
    let text = part("early", 18_000, Some(&outcome(&job, None)));
    assert_eq!(
        text,
        "#### The early stage (game tick 18000)\n\nThe numbers of early."
    );
    let lost = part("late", 216_000, None);
    assert!(lost.starts_with("#### The late stage (game tick 216000)"));
    assert!(lost.contains("left no outcome"), "{lost}");
}

#[test]
fn the_section_holds_every_stage_in_order_inside_one_pair_of_markers() {
    let joined = section(&["#### early".to_owned(), "#### late".to_owned()]);
    assert!(joined.starts_with(GAME_BEGIN) && joined.trim_end().ends_with(GAME_END));
    assert_eq!(joined.matches(GAME_BEGIN).count(), 1);
    let early = joined.find("#### early").expect("early");
    let late = joined.find("#### late").expect("late");
    assert!(early < late);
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

#[test]
fn the_join_checks_every_regression_against_the_current_description() {
    let mut stage = outcome("", None);
    let first = "game-score: stage-early/start arrived -9% because orders wait";
    let second = "game-score: stage-early/end idle +30% because builders wait";
    stage.regressions = super::declare::parse(&format!("{first}\n{second}")).0;
    for row in &mut stage.regressions {
        row.reason = "<reason>".into();
    }
    let outcomes = [("early".to_owned(), Some(stage))];
    let missing = |body: &str| super::explanations(&outcomes, || Ok(body.into())).unwrap();
    let both = missing("");
    assert_eq!(both.lines().count(), 2);
    assert_eq!(missing(&both), both);
    assert_eq!(
        missing(&format!("<!-- template\n{first}\n{second}\n-->")),
        both
    );
    assert_eq!(missing(&format!("<!-- {first} -->\n{second}\n{first}")), "");
    assert_eq!(missing(&format!("<!--\n{first}")), both);
    assert_eq!(missing(&format!("{first}<!-- hidden -->\n{second}")), "");
    assert_eq!(
        missing(&first.replace("/start", "")),
        "game-score: stage-early/end idle +30% because <reason>"
    );
    assert_eq!(missing(&first.replace("/start", "/end")), both);
    assert_eq!(missing(&format!("{first}\n{second}")), "");
    assert!(super::explanations(&outcomes, || Err("offline".into())).is_err());
    assert_eq!(
        super::explanations(&[], || panic!("no PR read")).unwrap(),
        ""
    );
}
