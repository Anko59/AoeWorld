use super::*;

fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]);
    command
}

#[test]
fn a_command_that_succeeds_is_finished_with_the_last_lines_it_wrote() {
    let finished = run(shell("echo one; echo two >&2"), Duration::from_secs(30)).expect("ran");
    assert!(finished.success);
    assert!(finished.tail.iter().any(|line| line == "one"));
    assert!(finished.tail.iter().any(|line| line == "two"));
    assert!(finished.seconds < 30.0);
}

#[test]
fn a_command_that_fails_says_so_and_keeps_its_last_lines_for_the_crash_line() {
    let finished = run(
        shell("for i in $(seq 1 40); do echo line$i >&2; done; exit 3"),
        Duration::from_secs(30),
    )
    .expect("ran");
    assert!(!finished.success);
    let text = finished.tail_text();
    assert!(text.ends_with("line40"), "{text}");
    assert!(
        !text.contains("line1 "),
        "only the last lines are kept: {text}"
    );
    assert!(finished.tail.len() <= 12);
}

#[test]
fn the_crash_line_leaves_out_the_blank_lines() {
    let finished = run(
        shell("echo error: one; echo; echo tip: two"),
        Duration::from_secs(30),
    )
    .expect("ran");
    assert_eq!(finished.tail_text(), "error: one | tip: two");
}

#[test]
fn a_command_that_outlives_its_deadline_is_killed_and_says_so() {
    let started = Instant::now();
    let finished = run(shell("sleep 60"), Duration::from_secs(1)).expect("ran");
    assert!(!finished.success);
    assert!(finished.tail_text().contains("killed after 1 s"));
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_program_that_does_not_exist_is_an_error_not_a_crash_line() {
    assert!(
        run(
            Command::new("/nonexistent/aoe-harness"),
            Duration::from_secs(5)
        )
        .is_err()
    );
}

#[test]
fn a_game_score_child_is_told_its_flags_and_its_own_target_directory() {
    let flags = vec!["--scenario".to_owned(), "late".to_owned()];
    let command = game_score(
        Path::new("/checkout/target/release/aoe-harness"),
        Path::new("/checkout"),
        Path::new("/checkout/target"),
        &flags,
    );
    assert_eq!(
        command.get_program(),
        "/checkout/target/release/aoe-harness"
    );
    let args: Vec<_> = command.get_args().collect();
    assert_eq!(args, ["game-score", "--scenario", "late"]);
    assert_eq!(command.get_current_dir(), Some(Path::new("/checkout")));
    let target = command
        .get_envs()
        .find(|(name, _)| *name == "CARGO_TARGET_DIR")
        .and_then(|(_, value)| value);
    assert_eq!(target, Some(std::ffi::OsStr::new("/checkout/target")));
}

#[test]
fn each_checkout_builds_into_its_own_target_directory() {
    assert_eq!(target(Path::new("/a/base")), Path::new("/a/base/target"));
    assert_eq!(
        binary(&target(Path::new("/a/base"))),
        Path::new("/a/base/target/release/aoe-harness")
    );
}

#[test]
fn a_game_score_child_never_sees_the_token_that_reads_github() {
    let command = game_score(
        Path::new("/checkout/target/release/aoe-harness"),
        Path::new("/checkout"),
        Path::new("/checkout/target"),
        &[],
    );
    for token in ["GITHUB_TOKEN", "GH_TOKEN"] {
        let removed = command
            .get_envs()
            .any(|(name, value)| name == token && value.is_none());
        assert!(
            removed,
            "{token} must be removed from the child's environment"
        );
    }
}

#[test]
fn the_fault_text_says_each_error_once_and_never_more_than_a_comment_line() {
    let finished = Finished {
        success: false,
        tail: vec![
            "game score: late, 100 seats".to_owned(),
            "error: headless match: invalid stored map package".to_owned(),
            "error: headless match: invalid stored map package".to_owned(),
            "error: game-score: the child at 1 workers failed".to_owned(),
        ],
        seconds: 1.0,
    };
    assert_eq!(
        finished.fault_text(),
        "error: headless match: invalid stored map package | error: game-score: the child at 1 workers failed"
    );
    let quiet = Finished {
        success: false,
        tail: vec!["killed after 1200 s".to_owned()],
        seconds: 1.0,
    };
    assert_eq!(quiet.fault_text(), "killed after 1200 s");
    let long = Finished {
        success: false,
        tail: vec![format!("error: {}", "x".repeat(2_000))],
        seconds: 1.0,
    };
    assert_eq!(long.fault_text().chars().count(), 600);
}

#[test]
fn only_the_early_stage_counts_instructions_in_its_job() {
    // Valgrind replays the late stage for about half an hour: it would not fit the job (#1304).
    use crate::game_score::pr::{ci::staged::Staged, real, tests::run_for};
    let mut run = run_for(Path::new("/h"));
    assert!(real::counts(&run), "a run without a stage counts");
    for (stage, counted) in [("early", true), ("middle", false), ("late", false)] {
        run.stage = Some(Staged {
            scenario: format!("stage-{stage}"),
            directory: std::path::PathBuf::from("/stages"),
            map_hash: run.map_hash.clone(),
            list_hash: "list".to_owned(),
            asked: false,
        });
        assert_eq!(real::counts(&run), counted, "{stage}");
    }
}

#[test]
fn a_stage_is_counted_by_phase_when_the_description_or_the_daily_run_asks() {
    use crate::game_score::pr::ci::staged::asked;
    let text = "Fixes a jam.\n\ngame-score-count: middle late\n";
    assert!(asked(text, None, "late") && asked(text, None, "middle"));
    assert!(!asked(text, None, "early"));
    assert!(!asked(
        "game-score: late arrived +5% because x",
        None,
        "late"
    ));
    assert!(asked("", Some("early,middle,late"), "early"));
    assert!(!asked("", Some(""), "early"));
    // Anywhere in a line, as the workflow's `contains` that lengthens the job.
    assert!(asked("- game-score-count: late", None, "late"));
    // Counted by phase is another game entry than not.
    let staged = |asked| crate::game_score::pr::ci::staged::Staged {
        scenario: "stage-late".to_owned(),
        directory: std::path::PathBuf::from("/stages"),
        map_hash: "map".to_owned(),
        list_hash: "list".to_owned(),
        asked,
    };
    assert_ne!(staged(true).keyed_map(), staged(false).keyed_map());
}

#[test]
fn only_the_late_stage_gets_its_longer_deadline() {
    let flags = |scenario: &str| vec!["--scenario".to_owned(), scenario.to_owned()];
    assert_eq!(deadline(&flags("stage-late")), LATE_DEADLINE);
    assert_eq!(deadline(&flags("stage-early")), PLAY_DEADLINE);
    let counted = |scenario: &str| {
        [
            flags(scenario),
            vec!["--count-slice".to_owned(), "20".to_owned()],
        ]
        .concat()
    };
    assert_eq!(
        deadline(&counted("stage-late")),
        LATE_DEADLINE + LATE_COUNT_DEADLINE
    );
    assert_eq!(
        deadline(&counted("stage-early")),
        PLAY_DEADLINE + COUNT_DEADLINE
    );
}
