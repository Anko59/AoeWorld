use super::super::super::numbers::{self, Limit};
use super::*;
use serde_json::json;

fn report(units: f64) -> Value {
    json!({"scenarios": [{"id": "stage-early", "windows": [
        {"id": "measure", "service": {"size": {"units": units}}, "efficiency": {}, "cost": {}}
    ]}]})
}

fn limit(above: Option<f64>, below: Option<f64>) -> Limit {
    Limit {
        scenario: "stage-early".into(),
        window: "measure".into(),
        above,
        below,
    }
}

fn spread() -> &'static Spread {
    Spread::committed().expect("the committed spread reads")
}

#[test]
fn a_number_past_its_limit_is_a_fault_and_one_inside_is_not() {
    let above = limit(Some(5000.0), None);
    let bound = [Bound {
        path: "size.units",
        limit: &above,
    }];
    assert_eq!(
        value(&report(4933.0)["scenarios"][0]["windows"][0], "size.units"),
        Some(4933.0)
    );
    assert!(crossed(&report(4933.0), &bound).is_empty());
    let faults = crossed(&report(5001.0), &bound);
    assert_eq!(
        faults,
        ["stage-early measure size.units: 5001 is above its limit 5000"]
    );
    let below = limit(None, Some(4000.0));
    let bound = [Bound {
        path: "size.units",
        limit: &below,
    }];
    assert!(crossed(&report(3999.0), &bound)[0].contains("below its limit 4000"));
    // Another scenario's report is not judged by this limit.
    let other = json!({"scenarios": [{"id": "stage-late", "windows": []}]});
    assert!(crossed(&other, &bound).is_empty());
}

#[test]
fn a_limit_stands_only_on_a_number_dev_held_still_for_seven_days() {
    let above = limit(Some(6000.0), None);
    let bound = Bound {
        path: "size.units",
        limit: &above,
    };
    let day = 86_400;
    let now = 100 * day;
    // One report stored eight days ago and none since: the game did not change, the number held.
    let quiet = [(now - 8 * day, report(4900.0))];
    assert_eq!(earned(&bound, &quiet, spread(), now), Ok(()));
    // A report from six days ago only: dev's number of seven days ago is unknown.
    let young = [(now - 6 * day, report(4900.0))];
    let error = earned(&bound, &young, spread(), now).unwrap_err();
    assert!(error.contains("7 days ago"), "{error}");
    assert!(earned(&bound, &[], spread(), now).is_err());
    // Later reports within the tolerance keep it; one beyond it does not.
    let still = [
        (now - 9 * day, report(4900.0)),
        (now - 2 * day, report(4950.0)),
    ];
    assert_eq!(earned(&bound, &still, spread(), now), Ok(()));
    let moved = [
        (now - 9 * day, report(4900.0)),
        (now - 2 * day, report(9000.0)),
    ];
    let error = earned(&bound, &moved, spread(), now).unwrap_err();
    assert!(error.contains("beyond its tolerance"), "{error}");
    // A move older than the seven days is history: only the report in force counts.
    let settled = [
        (now - 20 * day, report(100.0)),
        (now - 9 * day, report(4900.0)),
    ];
    assert_eq!(earned(&bound, &settled, spread(), now), Ok(()));
}

#[test]
fn a_limited_number_the_report_lacks_is_a_fault() {
    let above = limit(Some(6000.0), None);
    let bound = [Bound {
        path: "size.units",
        limit: &above,
    }];
    let without = json!({"scenarios": [{"id": "stage-early", "windows": [
        {"id": "measure", "service": {}, "efficiency": {}, "cost": {}}
    ]}]});
    assert!(crossed(&without, &bound)[0].contains("lacks it"));
}

#[test]
fn a_limit_is_either_above_or_below() {
    let rows = |limit: &str| {
        format!(
            r#"{{"doc": "", "hidden": [], "rows": [{{"path": "size.units", "label": "units",
            "kind": "effect", "better": "neither", "limits": [{limit}]}}]}}"#
        )
    };
    assert!(numbers::parse(&rows(r#"{"scenario": "stage-early", "above": 1}"#)).is_ok());
    for wrong in [
        r#"{"scenario": "stage-early"}"#,
        r#"{"scenario": "stage-early", "above": 1, "below": 0}"#,
        // A scenario that does not exist, one no stage job plays, a window it does not have.
        r#"{"scenario": "stage-erly", "above": 1}"#,
        r#"{"scenario": "natural", "above": 1}"#,
        r#"{"scenario": "stage-early", "window": "mesure", "above": 1}"#,
    ] {
        assert!(numbers::parse(&rows(wrong)).is_err(), "{wrong}");
    }
}
