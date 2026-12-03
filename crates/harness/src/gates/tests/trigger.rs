//! What the event of a run changes in its selection: the three jobs that run after merge only
//! are left out of a push to `dev`, and demanded on every other event that runs the `ci` cadence.
use super::*;
use crate::gates::trigger::Trigger;

const AFTER_MERGE: [&str; 3] = ["native-coverage", "qualification", "exhaustive"];

fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    }
}

fn chosen(trigger: Trigger, base: Option<&str>, paths: &[&str]) -> Selection {
    super::super::selection(
        &registry(),
        &rules(),
        graph(),
        "a".repeat(40),
        base.map(str::to_owned),
        paths.iter().map(|p| (*p).to_owned()).collect(),
        trigger,
    )
    .expect("selection")
}

fn expected_results(selection: &Selection) -> String {
    let mut results = BTreeMap::from([("select".to_owned(), "success")]);
    for (job, selected) in &selection.jobs {
        results.insert(job.clone(), if *selected { "success" } else { "skipped" });
    }
    serde_json::to_string(&results).unwrap()
}

#[test]
fn the_event_names_the_trigger() {
    let push = [("GITHUB_EVENT_NAME", "push"), ("GITHUB_REF_NAME", "dev")];
    assert_eq!(Trigger::from_env(false, env(&push)), Trigger::DevPush);
    let main = [("GITHUB_EVENT_NAME", "push"), ("GITHUB_REF_NAME", "main")];
    assert_eq!(Trigger::from_env(false, env(&main)), Trigger::Full);
    let daily = [
        ("GITHUB_EVENT_NAME", "schedule"),
        ("GITHUB_REF_NAME", "dev"),
    ];
    assert_eq!(Trigger::from_env(false, env(&daily)), Trigger::Full);
    let by_hand = [
        ("GITHUB_EVENT_NAME", "workflow_dispatch"),
        ("GITHUB_REF_NAME", "dev"),
    ];
    assert_eq!(Trigger::from_env(false, env(&by_hand)), Trigger::Full);
    // A hand-started run on a branch compares with its merge base, like a pull request.
    let branch = [
        ("GITHUB_EVENT_NAME", "workflow_dispatch"),
        ("GITHUB_REF_NAME", "feature"),
    ];
    assert_eq!(Trigger::from_env(true, env(&branch)), Trigger::PullRequest);
    let into_dev = [
        ("GITHUB_EVENT_NAME", "pull_request"),
        ("GITHUB_BASE_REF", "dev"),
    ];
    assert_eq!(
        Trigger::from_env(true, env(&into_dev)),
        Trigger::PullRequest
    );
    let stacked = [
        ("GITHUB_EVENT_NAME", "pull_request"),
        ("GITHUB_BASE_REF", "feature"),
    ];
    assert_eq!(Trigger::from_env(true, env(&stacked)), Trigger::PullRequest);
    let into_main = [
        ("GITHUB_EVENT_NAME", "pull_request"),
        ("GITHUB_BASE_REF", "main"),
    ];
    assert_eq!(Trigger::from_env(true, env(&into_main)), Trigger::Full);
    // Outside GitHub: a base is a pull request, no base is everything.
    assert_eq!(Trigger::from_env(true, env(&[])), Trigger::PullRequest);
    assert_eq!(Trigger::from_env(false, env(&[])), Trigger::Full);
}

#[test]
fn a_push_to_dev_leaves_out_the_three_after_merge_jobs_and_keeps_every_other_job() {
    let push = chosen(Trigger::DevPush, None, &[]);
    for (job, selected) in &push.jobs {
        assert_eq!(*selected, !AFTER_MERGE.contains(&job.as_str()), "{job}");
    }
    for job in AFTER_MERGE {
        assert!(push.reasons[job].contains("daily full run"), "{job}");
        assert!(
            push.reasons[job].contains("pull request into main"),
            "{job}"
        );
    }
    for gate in ["coverage", "test-exhaustive", "test-source-qualification"] {
        assert!(!push.gates.contains(&gate.to_owned()), "{gate}");
    }
    // What the dev build reads stays: the e2e evidence and the performance report of its revision.
    for gate in [
        "test-e2e",
        "perf-bundle",
        "perf-pressure",
        "game-score-ci",
        "fuzz-smoke",
    ] {
        assert!(push.gates.contains(&gate.to_owned()), "{gate}");
    }
}

#[test]
fn every_other_event_that_runs_the_ci_cadence_demands_the_three_jobs() {
    for (name, trigger, base) in [
        (
            "the daily run, a dispatch on dev, a push to main",
            Trigger::Full,
            None,
        ),
        (
            "a pull request into main",
            Trigger::Full,
            Some("b".repeat(40)),
        ),
    ] {
        let all = chosen(trigger, base.as_deref(), &["crates/simulation/src/lib.rs"]);
        for job in AFTER_MERGE {
            assert!(all.jobs[job], "{name}: {job}");
        }
    }
    let daily = chosen(Trigger::Full, None, &[]);
    assert!(daily.jobs.values().all(|selected| *selected));
    let pull_request = chosen(
        Trigger::PullRequest,
        Some("b"),
        &["crates/simulation/src/lib.rs"],
    );
    for job in AFTER_MERGE {
        assert!(!pull_request.jobs[job], "{job}");
    }
}

#[test]
fn required_accepts_the_three_jobs_skipped_on_a_push_and_demands_them_elsewhere() {
    let push = chosen(Trigger::DevPush, None, &[]);
    let manifest = serde_json::to_string(&push).unwrap();
    let results = expected_results(&push);
    check_selection(&manifest, &results, &push).expect("a push with the three jobs skipped");
    for job in AFTER_MERGE {
        // A job the push left out cannot have run, and a run that did not start it cannot pass.
        let ran = results.replace(
            &format!("\"{job}\":\"skipped\""),
            &format!("\"{job}\":\"success\""),
        );
        assert!(check_selection(&manifest, &ran, &push).is_err(), "{job}");
    }
    let daily = chosen(Trigger::Full, None, &[]);
    let daily_manifest = serde_json::to_string(&daily).unwrap();
    let daily_results = expected_results(&daily);
    check_selection(&daily_manifest, &daily_results, &daily).expect("the daily run, all jobs ran");
    // The push's manifest cannot stand in for the daily run's, nor for a pull request into main.
    assert!(check_selection(&manifest, &daily_results, &daily).is_err());
    for job in AFTER_MERGE {
        let skipped = daily_results.replace(
            &format!("\"{job}\":\"success\""),
            &format!("\"{job}\":\"skipped\""),
        );
        assert!(
            check_selection(&daily_manifest, &skipped, &daily).is_err(),
            "{job}"
        );
    }
    let release = chosen(
        Trigger::Full,
        Some(&"b".repeat(40)),
        &["crates/simulation/src/lib.rs"],
    );
    let release_manifest = serde_json::to_string(&release).unwrap();
    assert!(check_selection(&manifest, &expected_results(&release), &release).is_err());
    check_selection(&release_manifest, &expected_results(&release), &release)
        .expect("release pull request");
}
