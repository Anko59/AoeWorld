//! One comment, two writers: each keeps the other's part as it finds it, and says why a part that
//! is not there is not there.
use crate::perf_comment::{
    Job,
    blocks::{
        GAME_BEGIN, GAME_END, compose, for_game_writer, for_numbers_writer, game_of_run,
        game_placeholder, numbers_of, perf_of_run, perf_placeholder, with_game,
    },
    render::HEADER,
    settle::write_twice,
};
use std::{cell::RefCell, time::Duration};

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

/// A comment that holds `game` and `numbers` of run 7, written by one writer then the other.
fn both() -> String {
    compose(&game(7), &numbers(7))
}

/// What the other writer left when it composed before this writer's write landed: its own part
/// and the placeholder of this one.
fn placeholder_over_game() -> String {
    let jobs = [job("game-score", None)];
    compose(&game_placeholder(&jobs).expect("placeholder"), &numbers(7))
}

fn placeholder_over_numbers() -> String {
    let jobs = [job("target-performance", None)];
    compose(&game(7), &perf_placeholder(&jobs))
}

/// What a read of the comments gives: nothing, a comment (id and body) or an error.
type Read = Result<Option<(u64, String)>, String>;

struct Script {
    reads: RefCell<Vec<Read>>,
    writes: RefCell<Vec<(Option<u64>, String)>>,
}

impl Script {
    fn new(reads: Vec<Read>) -> Self {
        Self {
            reads: RefCell::new(reads.into_iter().rev().collect()),
            writes: RefCell::new(Vec::new()),
        }
    }

    /// Plays the game writer against the script and says how often it wrote.
    fn game_writer(&self) -> Result<usize, String> {
        let jobs = [job("target-performance", None)];
        let own = game(7);
        write_twice(
            &mut || self.reads.borrow_mut().pop().expect("a scripted read"),
            &mut |id, body| {
                self.writes.borrow_mut().push((id, body.to_owned()));
                Ok(())
            },
            &|existing| for_game_writer(&own, existing, 7, &jobs),
            &|body| game_of_run(body, 7) == Some(own.trim()),
            Duration::from_millis(1),
        )
    }

    fn numbers_writer(&self) -> Result<usize, String> {
        let jobs = [job("game-score", None)];
        let comment = format!("{HEADER}{}", numbers(7));
        let own = numbers_of(&comment).to_owned();
        write_twice(
            &mut || self.reads.borrow_mut().pop().expect("a scripted read"),
            &mut |id, body| {
                self.writes.borrow_mut().push((id, body.to_owned()));
                Ok(())
            },
            &|existing| for_numbers_writer(&comment, existing, 7, &jobs),
            &|body| perf_of_run(body, 7) == Some(own.as_str()),
            Duration::from_millis(1),
        )
    }
}

#[test]
fn a_game_part_written_over_by_a_placeholder_is_written_again_with_both_parts() {
    // The performance writer composed before the game section existed and wrote after it: the
    // second read shows the placeholder where the game section was.
    let script = Script::new(vec![
        Ok(Some((5, format!("{HEADER}{}", numbers(7))))),
        Ok(Some((5, placeholder_over_game()))),
    ]);
    assert_eq!(script.game_writer(), Ok(2));
    let writes = script.writes.borrow();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[1].0, Some(5), "the same comment, in place");
    let last = &writes[1].1;
    assert_eq!(game_of_run(last, 7), Some(game(7).as_str()));
    assert_eq!(perf_of_run(last, 7), Some(numbers(7).trim()));
    assert!(!last.contains("still running"), "{last}");
}

#[test]
fn a_performance_part_written_over_by_a_placeholder_is_written_again_with_both_parts() {
    let script = Script::new(vec![
        Ok(Some((5, compose(&game(7), "nothing yet")))),
        Ok(Some((5, placeholder_over_numbers()))),
    ]);
    assert_eq!(script.numbers_writer(), Ok(2));
    let last = script.writes.borrow()[1].1.clone();
    assert_eq!(perf_of_run(&last, 7), Some(numbers(7).trim()));
    assert_eq!(game_of_run(&last, 7), Some(game(7).as_str()));
    assert!(!last.contains("still running"), "{last}");
}

#[test]
fn a_part_that_is_still_there_is_written_once() {
    let script = Script::new(vec![
        Ok(Some((5, format!("{HEADER}{}", numbers(7))))),
        Ok(Some((5, both()))),
    ]);
    assert_eq!(script.game_writer(), Ok(1));
    assert_eq!(script.writes.borrow().len(), 1);
}

#[test]
fn a_comment_created_by_the_first_write_is_found_by_the_second_read() {
    let script = Script::new(vec![Ok(None), Ok(Some((9, both())))]);
    assert_eq!(script.game_writer(), Ok(1));
    assert_eq!(
        script.writes.borrow()[0].0,
        None,
        "the first write creates it"
    );
}

#[test]
fn a_second_read_that_fails_leaves_the_first_write_standing() {
    for second in [Err("gh: 502".to_owned()), Ok(None)] {
        let script = Script::new(vec![
            Ok(Some((5, format!("{HEADER}{}", numbers(7))))),
            second,
        ]);
        assert_eq!(script.game_writer(), Ok(1));
        assert_eq!(script.writes.borrow().len(), 1);
    }
}

#[test]
fn the_second_write_comes_from_what_is_read_then_and_not_from_the_first_read() {
    // Between the two reads the other writer moved on to a newer run: its part is the new one.
    let placeholder = game_placeholder(&[job("game-score", None)]).expect("placeholder");
    let newer = compose(&placeholder, &numbers(8));
    let script = Script::new(vec![
        Ok(Some((5, format!("{HEADER}{}", numbers(7))))),
        Ok(Some((5, newer))),
    ]);
    assert_eq!(script.game_writer(), Ok(2));
    let last = script.writes.borrow()[1].1.clone();
    assert_eq!(game_of_run(&last, 7), Some(game(7).as_str()));
    assert_eq!(
        perf_of_run(&last, 7),
        None,
        "numbers of another run are not kept"
    );
    assert!(last.contains("The `target-performance` job is still running"));
}
