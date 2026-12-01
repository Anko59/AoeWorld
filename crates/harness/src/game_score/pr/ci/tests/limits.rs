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
fn a_limit_stands_only_on_seven_days_of_still_dev_numbers() {
    let above = limit(Some(6000.0), None);
    let bound = Bound {
        path: "size.units",
        limit: &above,
    };
    let day = 86_400;
    let week: Vec<(u64, Value)> = (0..7)
        .map(|d| (d * day + 100, report(4900.0 + d as f64)))
        .collect();
    assert_eq!(earned(&bound, &week, spread()), Ok(()));
    // Six days are not enough, even still.
    let error = earned(&bound, &week[..6], spread()).unwrap_err();
    assert!(error.contains("6 day(s)"), "{error}");
    // Seven runs on fewer days are not seven days.
    let one_day: Vec<(u64, Value)> = (0..7).map(|n| (n * 60, report(4900.0))).collect();
    assert!(earned(&bound, &one_day, spread()).is_err());
    // A number that moved beyond its tolerance earns nothing.
    let mut moving = week.clone();
    moving[3].1 = report(9000.0);
    let error = earned(&bound, &moving, spread()).unwrap_err();
    assert!(error.contains("beyond its tolerance"), "{error}");
    assert!(
        earned(&bound, &[], spread())
            .unwrap_err()
            .contains("dev has none")
    );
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
    ] {
        assert!(numbers::parse(&rows(wrong)).is_err(), "{wrong}");
    }
}
