//! What the server's process and its machine used, read once a minute from
//! `/proc`. A system without it gives nothing.
use serde::{Deserialize, Serialize};
use std::{fs, time::Instant};

/// Bytes.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Memory {
    /// Of the server's process, in memory and swapped out.
    pub process: u64,
    pub process_swap: u64,
    /// Of the machine: what a program could still take, and all there is.
    pub free: u64,
    pub total: u64,
}

/// Cores kept busy since the reading before.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Processor {
    pub process: f64,
    pub machine: f64,
    pub cores: usize,
}

/// The value of `name:  1234 kB` in a file of `/proc`.
fn kilobytes(text: &str, name: &str) -> Option<u64> {
    let line = text.lines().find_map(|line| line.strip_prefix(name))?;
    let number = line.trim_start_matches(':').split_whitespace().next()?;
    Some(number.parse::<u64>().ok()? * 1024)
}

pub(super) fn memory() -> Option<Memory> {
    let process = fs::read_to_string("/proc/self/status").ok()?;
    let machine = fs::read_to_string("/proc/meminfo").ok()?;
    Some(Memory {
        process: kilobytes(&process, "VmRSS")?,
        process_swap: kilobytes(&process, "VmSwap").unwrap_or(0),
        free: kilobytes(&machine, "MemAvailable")?,
        total: kilobytes(&machine, "MemTotal")?,
    })
}

/// Busy and all clock ticks of the machine: the first line of `/proc/stat`.
fn machine_ticks(text: &str) -> Option<(u64, u64)> {
    let mut words = text.lines().next()?.split_whitespace();
    (words.next()? == "cpu").then_some(())?;
    let ticks: Vec<u64> = words.map_while(|word| word.parse().ok()).collect();
    // The guests' time after these is already in user and nice.
    let &[user, nice, system, idle, iowait, irq, softirq, steal, ..] = ticks.as_slice() else {
        return None;
    };
    let busy = user + nice + system + irq + softirq + steal;
    Some((busy, busy + idle + iowait))
}

#[cfg(unix)]
fn process_seconds() -> Option<f64> {
    use nix::time::{ClockId, clock_gettime};
    let time = clock_gettime(ClockId::CLOCK_PROCESS_CPUTIME_ID).ok()?;
    Some(time.tv_sec() as f64 + time.tv_nsec() as f64 / 1e9)
}
#[cfg(not(unix))]
fn process_seconds() -> Option<f64> {
    None
}

/// The counters at one moment.
pub(super) struct Counters {
    at: Instant,
    process: f64,
    machine: (u64, u64),
}

impl Counters {
    pub(super) fn now() -> Option<Self> {
        Some(Self {
            at: Instant::now(),
            process: process_seconds()?,
            machine: machine_ticks(&fs::read_to_string("/proc/stat").ok()?)?,
        })
    }

    /// The cores busy between `earlier` and this moment.
    pub(super) fn since(&self, earlier: &Self) -> Option<Processor> {
        let seconds = self.at.duration_since(earlier.at).as_secs_f64();
        let ticks = self.machine.1.checked_sub(earlier.machine.1)?;
        if seconds <= 0.0 || ticks == 0 {
            return None;
        }
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let busy = self.machine.0.saturating_sub(earlier.machine.0) as f64 / ticks as f64;
        Some(Processor {
            process: (self.process - earlier.process) / seconds,
            machine: busy * cores as f64,
            cores,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_the_system_are_read_as_bytes_and_busy_ticks() {
        let status = "Name:\taoe-server\nVmRSS:\t  2048 kB\nVmSwap:\t       4 kB\n";
        assert_eq!(kilobytes(status, "VmRSS"), Some(2 << 20));
        assert_eq!(kilobytes(status, "VmSwap"), Some(4096));
        assert_eq!(kilobytes(status, "VmPeak"), None);
        let stat = "cpu  10 1 5 80 4 0 2 0 7 0\ncpu0 1 1 1 1\n";
        assert_eq!(machine_ticks(stat), Some((18, 102)));
        assert_eq!(machine_ticks("intr 5"), None);
    }

    #[test]
    fn half_the_machine_busy_is_half_its_cores() {
        let earlier = Counters {
            at: Instant::now(),
            process: 1.0,
            machine: (100, 1_000),
        };
        let later = Counters {
            at: earlier.at + std::time::Duration::from_secs(2),
            process: 4.0,
            machine: (200, 1_200),
        };
        let used = later.since(&earlier).unwrap();
        assert_eq!(used.process, 1.5);
        assert_eq!(used.machine, used.cores as f64 / 2.0);
        assert!(earlier.since(&later).is_none());
    }
}
