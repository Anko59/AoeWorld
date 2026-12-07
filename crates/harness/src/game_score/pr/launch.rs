//! The child processes of the flow: the release build of a checkout and the game score runs of
//! its binary. Their output goes to the terminal as it arrives and its last lines are kept, so a
//! crash can be told in words.
use super::super::BoxError;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// A cold release build of the harness in a container with four jobs.
pub(super) const BUILD_DEADLINE: Duration = Duration::from_secs(45 * 60);
/// Four runs of about a minute each, with room for a loaded machine.
pub(super) const PLAY_DEADLINE: Duration = Duration::from_secs(20 * 60);
/// The late stage plays about 1,000 s at one worker and 770 s at four, one after the other (12-07),
/// with room for a loaded machine; its job has 150 minutes (#1408).
pub(super) const LATE_DEADLINE: Duration = Duration::from_secs(45 * 60);
/// What the plays under Valgrind add when the flags ask for counted instructions: each scenario
/// is played once more at about seven times its pace up to its last slice, twice on a push.
pub(super) const COUNT_DEADLINE: Duration = Duration::from_secs(40 * 60);
/// The same on the late stage: its 133k-unit list at one worker under Valgrind outlived 56
/// minutes of counting on #1493 (12-07), against 33 on the 67k-unit list of 12-03.
pub(super) const LATE_COUNT_DEADLINE: Duration = Duration::from_secs(120 * 60);

/// The deadline of a play with `flags`: longer when it counts instructions.
pub(super) fn deadline(flags: &[String]) -> Duration {
    let counted = flags.iter().any(|flag| flag == "--count-slice");
    let twice = flags.iter().any(|flag| flag == "--count-twice");
    let (play, count) = if flags.iter().any(|flag| flag == "stage-late") {
        (LATE_DEADLINE, LATE_COUNT_DEADLINE)
    } else {
        (PLAY_DEADLINE, COUNT_DEADLINE)
    };
    match (counted, twice) {
        (false, _) => play,
        (true, false) => play + count,
        (true, true) => play + 2 * count,
    }
}

pub(super) struct Finished {
    pub success: bool,
    /// The last lines either stream wrote.
    pub tail: Vec<String>,
    pub seconds: f64,
}

impl Finished {
    pub(super) fn tail_text(&self) -> String {
        self.tail
            .iter()
            .filter(|line| !line.trim().is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// What went wrong, for a sentence in the comment: the error lines (each once, eight children
    /// that fail the same way say it once), else the last lines. At most 600 characters.
    pub(super) fn fault_text(&self) -> String {
        let mut errors: Vec<&str> = Vec::new();
        for line in self.tail.iter().map(|line| line.trim()) {
            if line.contains("error") && !errors.contains(&line) {
                errors.push(line);
            }
        }
        let text = if errors.is_empty() {
            self.tail_text()
        } else {
            errors.join(" | ")
        };
        text.chars().take(600).collect()
    }
}

/// Runs `command` to its end or to `deadline`; both streams are echoed to the standard error.
pub(super) fn run(mut command: Command, deadline: Duration) -> Result<Finished, BoxError> {
    let started = Instant::now();
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Its own process group, so the deadline can end the child and what it started: a
    // grandchild that keeps the pipes open would otherwise hold this call until it ends.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn()?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err("the child's streams are not piped".into());
    };
    let streams = [
        crate::game_map::spawn_tail(stdout, true),
        crate::game_map::spawn_tail(stderr, true),
    ];
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if started.elapsed() > deadline {
            #[cfg(unix)]
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(child.id() as i32),
                nix::sys::signal::Signal::SIGKILL,
            );
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut tail: Vec<String> = Vec::new();
    for stream in streams {
        tail.extend(stream.join().unwrap_or_default());
    }
    let seconds = started.elapsed().as_secs_f64();
    match status {
        Some(status) => Ok(Finished {
            success: status.success(),
            tail,
            seconds,
        }),
        None => {
            tail.push(format!("killed after {} s", deadline.as_secs()));
            Ok(Finished {
                success: false,
                tail,
                seconds,
            })
        }
    }
}

/// Where cargo puts the release binary of the checkout at `root`.
pub(super) fn binary(target: &Path) -> PathBuf {
    target.join("release/aoe-harness")
}

pub(super) fn target(root: &Path) -> PathBuf {
    root.join("target")
}

/// What the children of a run never see: the token that lets the orchestrator read GitHub. A build
/// script or a game of the code under test has no use for it.
const TOKENS: [&str; 2] = ["GITHUB_TOKEN", "GH_TOKEN"];

/// The release build of the harness in `root`, into `target`.
/// With `line_tables`, the build carries the line tables that phases need (`profile`).
pub(super) fn build(root: &Path, target: &Path, line_tables: bool) -> Result<Finished, BoxError> {
    let mut command = Command::new("cargo");
    command
        .args(["build", "--release", "--locked", "-p", "aoe-harness"])
        .current_dir(root)
        .env("CARGO_TARGET_DIR", target);
    if line_tables {
        command.env("CARGO_PROFILE_RELEASE_DEBUG", "line-tables-only");
    }
    for token in TOKENS {
        command.env_remove(token);
    }
    run(command, BUILD_DEADLINE)
}

/// What a game score child is told: `game-score` and its flags, run from `root`.
pub(super) fn game_score(binary: &Path, root: &Path, target: &Path, flags: &[String]) -> Command {
    let mut command = Command::new(binary);
    command
        .arg("game-score")
        .args(flags)
        .current_dir(root)
        .env("CARGO_TARGET_DIR", target);
    for token in TOKENS {
        command.env_remove(token);
    }
    command
}

#[cfg(test)]
#[path = "tests/launch.rs"]
mod tests;
