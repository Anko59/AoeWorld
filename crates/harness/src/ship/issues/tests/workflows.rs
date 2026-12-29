use super::*;

#[test]
fn the_last_five_completed_runs_must_all_be_failures() {
    let mut runs: Vec<_> = [
        "failure",
        "startup_failure",
        "timed_out",
        "failure",
        "failure",
    ]
    .into_iter()
    .map(|value| Run {
        id: 1,
        conclusion: Some(value.into()),
    })
    .collect();
    assert!(failed(&runs));
    assert!(!failed(&runs[..4]));
    for other in [
        Some("success"),
        Some("cancelled"),
        Some("skipped"),
        Some("neutral"),
        None,
    ] {
        runs[2].conclusion = other.map(str::to_owned);
        assert!(!failed(&runs));
    }
}
