//! One comment, two writers: each keeps the other's part as it finds it, and says why a part that
//! is not there is not there.
use crate::perf_comment::{
    Job,
    blocks::{
        GAME_BEGIN, GAME_END, compose, game_of_run, game_placeholder, perf_of_run,
        perf_placeholder, with_game,
    },
    render::HEADER,
};

fn job(name: &str, conclusion: Option<&str>) -> Job {
    Job {
        name: name.to_owned(),
        conclusion: conclusion.map(str::to_owned),
        seconds: None,
    }
}

fn game(run: u64) -> String {
    format!(
        "{GAME_BEGIN}\n### Game score (informational)\n\nThe `game-score` job of [run {run}](https://github.com/o/r/actions/runs/{run}): same game.\n{GAME_END}"
    )
}

fn numbers(run: u64) -> String {
    format!(
        "The `target-performance` job of [run {run}](https://github.com/o/r/actions/runs/{run}) measured revision `abc`.\n\n| Metric | dev | this PR |\n|---|---:|---:|\n"
    )
}

#[test]
fn the_game_section_comes_first_and_the_performance_numbers_follow() {
    let body = compose(&game(7), &numbers(7));
    assert!(body.starts_with(HEADER));
    let game_at = body.find(GAME_BEGIN).expect("game");
    let numbers_at = body
        .find("The `target-performance` job of")
        .expect("numbers");
    assert!(HEADER.len() == game_at && game_at < numbers_at, "{body}");
    assert!(body.ends_with('\n'));
}

#[test]
fn the_performance_writer_puts_the_game_section_in_front_of_its_own_comment() {
    let own = format!("{HEADER}{}", numbers(7));
    let body = with_game(&own, &game(7));
    assert_eq!(body, compose(&game(7), &numbers(7)));
    assert!(body.contains("same game"));
}

#[test]
fn each_writer_finds_the_other_writers_part_of_its_own_run() {
    let body = compose(&game(7), &numbers(7));
    assert_eq!(game_of_run(&body, 7), Some(game(7).as_str()));
    assert_eq!(perf_of_run(&body, 7), Some(numbers(7).trim()));
    // The same comment read by a later run: nothing in it is that run's.
    assert_eq!(game_of_run(&body, 8), None);
    assert_eq!(perf_of_run(&body, 8), None);
    // And a run 70 is not a run 7.
    assert_eq!(game_of_run(&body, 70), None);
}

#[test]
fn the_numbers_of_a_comment_that_has_no_game_section_are_what_follows_its_heading() {
    let old = format!("{HEADER}{}", numbers(7));
    assert_eq!(game_of_run(&old, 7), None);
    assert_eq!(perf_of_run(&old, 7), Some(numbers(7).trim()));
}

#[test]
fn a_part_not_written_yet_says_what_its_job_is_doing() {
    let jobs = [
        job("game-score", None),
        job("target-performance", Some("skipped")),
    ];
    let game = game_placeholder(&jobs).expect("the run has the job");
    assert!(game.starts_with(GAME_BEGIN) && game.ends_with(GAME_END));
    assert!(game.contains("The `game-score` job is still running; it writes its part"));
    assert_eq!(
        perf_placeholder(&jobs),
        "The `target-performance` job did not run: no changed path can affect what it measures."
    );
    let ended = [job("game-score", Some("failure"))];
    assert!(
        game_placeholder(&ended)
            .expect("job")
            .contains("ended (failure), so nothing was measured")
    );
    let silent = [job("target-performance", Some("success"))];
    assert_eq!(
        perf_placeholder(&silent),
        "The `target-performance` job ended without writing its part (the comment step failed)."
    );
}

#[test]
fn a_run_without_the_job_has_no_placeholder_for_it() {
    let jobs = [job("static", Some("success"))];
    assert_eq!(game_placeholder(&jobs), None);
    assert_eq!(
        perf_placeholder(&jobs),
        "The `target-performance` job is not part of this run."
    );
}

#[test]
fn a_placeholder_is_a_game_section_the_game_job_replaces() {
    let jobs = [job("game-score", None)];
    let first = compose(&game_placeholder(&jobs).expect("placeholder"), &numbers(7));
    // The game job's own text replaces the block and keeps the numbers.
    let kept = perf_of_run(&first, 7).expect("numbers of the run");
    let second = compose(&game(7), kept);
    assert!(second.contains("same game") && !second.contains("still running"));
    assert_eq!(second.matches(GAME_BEGIN).count(), 1);
    assert!(second.contains("measured revision `abc`"));
}
