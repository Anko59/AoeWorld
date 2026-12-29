//! CPU and memory of the processes and containers the run starts.
use super::{BoxError, Options};
use std::{fs, process::Command};

/// `cargo build` arguments for the release server; `--profile` adds the
/// sampling profiler and line tables (symbols of inlined frames).
pub(super) fn server_build_args(options: &Options) -> Vec<&'static str> {
    let mut args = vec!["build", "--release", "--locked", "-p", "aoe-server"];
    if options.profile.is_some() {
        args.extend([
            "--features",
            "sampling-profiler",
            "--config",
            "profile.release.debug=\"line-tables-only\"",
        ]);
    }
    args
}

/// The server's sampling-profiler environment for `--profile`.
pub(super) fn profile_env(options: &Options, command: &mut Command) -> Result<(), BoxError> {
    if let Some(path) = &options.record_commands {
        let cache = std::env::current_dir()?.join(".cache");
        fs::create_dir_all(&cache)?;
        let parent = path.parent().ok_or("recording needs a parent directory")?;
        fs::create_dir_all(parent)?;
        if !fs::canonicalize(parent)?.starts_with(fs::canonicalize(cache)?) {
            return Err("recordings must stay under this checkout's .cache".into());
        }
        if path.exists() {
            return Err("recording already exists".into());
        }
        command
            .env("AOE_RECORD_COMMANDS", path)
            .env("AOE_RECORD_TICKS", options.record_ticks.to_string());
    }
    if let Some(directory) = &options.profile {
        // The window counts from server start, before the measured minutes; a
        // window ending after the run would exit "successfully" with no profile.
        let window = options.profile_after + options.profile_seconds;
        if window as f64 > options.minutes * 60.0 {
            return Err(format!(
                "--profile-after {} + --profile-seconds {} = {window} s ends after the {} s run; \
                 shorten the window or raise --minutes",
                options.profile_after,
                options.profile_seconds,
                options.minutes * 60.0
            )
            .into());
        }
        fs::create_dir_all(directory)?;
        command
            .env("AOE_SAMPLING_PROFILE", fs::canonicalize(directory)?)
            .env(
                "AOE_SAMPLING_PROFILE_AFTER",
                options.profile_after.to_string(),
            )
            .env(
                "AOE_SAMPLING_PROFILE_SECONDS",
                options.profile_seconds.to_string(),
            );
    }
    Ok(())
}

/// Clock ticks per second of `/proc/<pid>/stat` times (Linux fixes it at 100).
const CLOCK_TICKS: f64 = 100.0;

/// Cumulative CPU seconds and resident MiB of one process.
pub(super) fn process(pid: u32) -> Option<(f64, u64)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command name may contain spaces; fields count from the closing parenthesis.
    let fields: Vec<&str> = stat[stat.rfind(')')? + 2..].split_whitespace().collect();
    let user: f64 = fields.get(11)?.parse().ok()?;
    let system: f64 = fields.get(12)?.parse().ok()?;
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let rss_kib: u64 = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    Some(((user + system) / CLOCK_TICKS, rss_kib / 1024))
}

/// The release server's command, at nice 19 under `--nice`.
pub(super) fn server_command(options: &Options, root: &std::path::Path) -> Command {
    let server = root.join("target/release/aoe-server");
    if options.nice {
        let mut command = Command::new("nice");
        command.args(["-n", "19"]).arg(server);
        command
    } else {
        Command::new(server)
    }
}
