//! Read final cgroup usage before Docker removes the workload container.
use std::{error::Error, fs, process::Command};

pub(super) fn container(args: &[String]) -> Result<i32, Box<dyn Error>> {
    let (program, args) = args.split_first().ok_or("missing container command")?;
    let status = Command::new(program).args(args).status()?;
    let peak =
        fs::read_to_string("/sys/fs/cgroup/memory.peak").unwrap_or_else(|_| "unavailable".into());
    let events = fs::read_to_string("/sys/fs/cgroup/memory.events").unwrap_or_default();
    eprintln!("resource: container_peak_bytes={}", peak.trim());
    if let Some(kill) = memory_kill(&events) {
        eprintln!("resource: {kill}");
    }
    Ok(status.code().unwrap_or(137))
}

/// What killed a program for memory, from the `memory.events` of its container. `oom_kill`
/// also counts the kills of a machine that ran out as a whole; `oom` counts only the times
/// this container reached its own cap.
pub(super) fn memory_kill(events: &str) -> Option<&'static str> {
    let count = |name: &str| {
        events
            .lines()
            .filter_map(|line| line.split_once(' '))
            .find_map(|(event, count)| (event == name).then_some(count))
    };
    if count("oom_kill").is_none_or(|kills| kills == "0") {
        return None;
    }
    Some(if count("oom") == Some("0") {
        "the machine ran out of memory, not this container: the kernel killed a program below the cap (run fewer jobs at once, then retry)"
    } else {
        "container exceeded its memory cap (kernel OOM kill)"
    })
}
