use super::*;

fn run(number: u64, conclusion: Option<&str>) -> serde_json::Value {
    serde_json::json!({
        "id": number + 1000, "run_number": number, "event": "push", "conclusion": conclusion,
        "head_sha": format!("{number:040x}"), "created_at": "2026-12-25T06:13:09Z",
        "display_title": format!("Merge `{number}`"),
        "html_url": format!("https://github.com/project/checkout/actions/runs/{}", number + 1000)
    })
}

fn listing(items: &[serde_json::Value]) -> String {
    serde_json::json!({ "workflow_runs": items }).to_string()
}

fn parsed(items: &[serde_json::Value]) -> Vec<Run> {
    serde_json::from_str::<Runs>(&listing(items))
        .unwrap()
        .workflow_runs
}

const RED: Option<&str> = Some("failure");
const GREEN: Option<&str> = Some("success");

#[test]
fn the_merge_that_broke_dev_is_the_first_red_one_after_a_green_one() {
    // Out of order: a merge's run may end after that of a later merge.
    let runs = parsed(&[
        run(3, RED),
        run(5, None),
        run(1, RED),
        run(4, RED),
        run(2, GREEN),
    ]);
    match checks(&runs) {
        Checks::Red {
            latest,
            first,
            green,
            silent,
        } => {
            assert_eq!((latest.run_number, first.run_number), (4, 3));
            assert_eq!((green.unwrap().run_number, silent), (2, 0));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        checks(&parsed(&[run(6, GREEN), run(5, RED)])),
        Checks::Green(run) if run.run_number == 6
    ));
    assert_eq!(checks(&[]), Checks::Unknown);
    assert_eq!(checks(&parsed(&[run(1, None)])), Checks::Unknown);
    assert!(checks(&parsed(&[run(1, Some("timed_out"))])).is_red());
}

#[test]
fn a_merge_without_a_result_is_not_passed_over_in_silence() {
    let runs = parsed(&[
        run(4, RED),
        run(3, None),
        run(2, Some("cancelled")),
        run(1, GREEN),
    ]);
    let state = checks(&runs);
    assert!(matches!(state, Checks::Red { silent: 2, .. }), "{state:?}");
    let text = state.red_text("- x\n");
    assert!(
        text.contains("2 merge(s) between the two have no result"),
        "{text}"
    );
    let runs = parsed(&[run(4, RED)]);
    let text = checks(&runs).red_text("- x\n");
    assert!(text.contains("an older merge may be the cause"), "{text}");
}
