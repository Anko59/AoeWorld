//! The two writers of the one performance comment. `target-performance` writes the performance
//! numbers and `game-score` writes the game section; each keeps the other's part of the comment as
//! it finds it, so one comment per pull request holds both, whatever order the jobs end in. A part
//! the other job has not written yet is a sentence that says why: the job is still running, did not
//! run for this change, or ended badly.
use super::{Job, render::HEADER};

/// The first and last line of the game section: the game score's block of the comment.
pub(crate) const GAME_BEGIN: &str = "<!-- aoe-game-score -->";
pub(crate) const GAME_END: &str = "<!-- /aoe-game-score -->";

/// The job names the two parts come from.
pub(super) const GAME_JOB: &str = "game-score";
pub(super) const PERF_JOB: &str = "target-performance";

/// The game section of `body`, markers included.
fn game_block(body: &str) -> Option<&str> {
    let start = body.find(GAME_BEGIN)?;
    let end = start + body[start..].find(GAME_END)? + GAME_END.len();
    Some(&body[start..end])
}

/// Whether `text` links to the CI run `run`: a part of the comment that another run wrote is not
/// kept, since it says nothing about this one.
fn of_run(text: &str, run: u64) -> bool {
    text.contains(&format!("/actions/runs/{run})"))
}

/// The game section of the comment `body` when run `run` wrote it.
pub(super) fn game_of_run(body: &str, run: u64) -> Option<&str> {
    game_block(body).filter(|block| of_run(block, run))
}

/// The performance numbers of the comment `body` when run `run` wrote them.
pub(super) fn perf_of_run(body: &str, run: u64) -> Option<&str> {
    Some(perf_part(body)).filter(|numbers| !numbers.is_empty() && of_run(numbers, run))
}

/// The performance numbers of `body`: what follows the heading and the game section.
fn perf_part(body: &str) -> &str {
    let rest = match game_block(body) {
        Some(block) => {
            let start = body.find(block).unwrap_or(0);
            &body[start + block.len()..]
        }
        None => body.strip_prefix(HEADER).unwrap_or(body),
    };
    rest.trim()
}

/// The whole comment from its two parts. A part is text, never nothing.
pub(super) fn compose(game: &str, perf: &str) -> String {
    format!("{HEADER}{}\n\n{}\n", game.trim(), perf.trim())
}

/// `comment` (the heading and the performance numbers, as `render::comment` writes it) with the
/// game section `game` first.
pub(super) fn with_game(comment: &str, game: &str) -> String {
    compose(game, comment.strip_prefix(HEADER).unwrap_or(comment))
}

/// What a job that has not written its part is doing, as a sentence: `job` is its name in the
/// list of the run's jobs.
fn state(jobs: &[Job], job: &str) -> Option<String> {
    let job = jobs.iter().find(|candidate| candidate.name == job)?;
    Some(match job.conclusion.as_deref() {
        Some("skipped") => "did not run: no changed path can affect what it measures".to_owned(),
        None => "is still running; it writes its part of this comment when it ends".to_owned(),
        Some("success") => "ended without writing its part (the comment step failed)".to_owned(),
        Some(other) => format!("ended ({other}), so nothing was measured"),
    })
}

/// The game section before the `game-score` job writes it; `None` when this run has no such job.
pub(super) fn game_placeholder(jobs: &[Job]) -> Option<String> {
    let state = state(jobs, GAME_JOB)?;
    Some(format!(
        "{GAME_BEGIN}\n### Real-map games (informational)\n\nThe real-map games job {state}.\n{GAME_END}"
    ))
}

/// The performance numbers before the `target-performance` job writes them.
pub(super) fn perf_placeholder(jobs: &[Job]) -> String {
    match state(jobs, PERF_JOB) {
        Some(state) => format!("The `{PERF_JOB}` job {state}."),
        None => format!("The `{PERF_JOB}` job is not part of this run."),
    }
}

/// The numbers of `comment` as `render::comment` writes it: what follows its heading.
pub(super) fn numbers_of(comment: &str) -> &str {
    comment.strip_prefix(HEADER).unwrap_or(comment).trim()
}

/// The comment the performance writer writes: its `numbers` (`render::comment`) with the game
/// section the comment `existing` holds when run `run` wrote it, else the placeholder of the job.
pub(super) fn for_numbers_writer(
    numbers: &str,
    existing: Option<&str>,
    run: u64,
    jobs: &[Job],
) -> String {
    let game = existing
        .and_then(|body| game_of_run(body, run))
        .map(str::to_owned)
        .or_else(|| game_placeholder(jobs));
    match game {
        Some(game) => with_game(numbers, &game),
        None => numbers.to_owned(),
    }
}

/// The comment the game writer writes: its `game` section with the numbers the comment `existing`
/// holds when run `run` wrote them, else the placeholder of the job.
pub(super) fn for_game_writer(
    game: &str,
    existing: Option<&str>,
    run: u64,
    jobs: &[Job],
) -> String {
    let numbers = existing
        .and_then(|body| perf_of_run(body, run))
        .map_or_else(|| perf_placeholder(jobs), str::to_owned);
    compose(game, &numbers)
}
