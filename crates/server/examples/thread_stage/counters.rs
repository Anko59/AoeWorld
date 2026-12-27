//! Process CPU and user instructions of all threads. The inherited counter
//! must be opened before starting either the async runtime or a worker.
#[cfg(target_os = "linux")]
use perf_event::{Builder, Counter, events::Hardware};

#[derive(Default)]
pub(super) struct Counters {
    #[cfg(target_os = "linux")]
    instructions: Option<Counter>,
}

impl Counters {
    pub(super) fn open() -> Self {
        #[cfg(target_os = "linux")]
        {
            let opened = Builder::new(Hardware::INSTRUCTIONS)
                .observe_self()
                .any_cpu()
                .inherit(true)
                .pinned(true)
                .exclude_kernel(true)
                .exclude_hv(true)
                .build()
                .and_then(|mut counter| {
                    counter.enable()?;
                    Ok(counter)
                });
            match opened {
                Ok(counter) => Self {
                    instructions: Some(counter),
                },
                Err(error) => {
                    eprintln!("No process instruction count: {error}");
                    Self::default()
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        Self::default()
    }

    pub(super) fn instructions(&mut self) -> Option<u64> {
        #[cfg(target_os = "linux")]
        {
            let count = self.instructions.as_mut()?.read_count_and_time().ok()?;
            (count.time_enabled > 0 && count.time_running == count.time_enabled)
                .then_some(count.count)
        }
        #[cfg(not(target_os = "linux"))]
        None
    }
}

#[cfg(unix)]
pub(super) fn cpu_ns() -> Option<u64> {
    use nix::time::{ClockId, clock_gettime};
    let now = clock_gettime(ClockId::CLOCK_PROCESS_CPUTIME_ID).ok()?;
    Some(now.tv_sec() as u64 * 1_000_000_000 + now.tv_nsec() as u64)
}

#[cfg(not(unix))]
pub(super) fn cpu_ns() -> Option<u64> {
    None
}

/// Sample outside the timed interval. Voluntary switches include parking,
/// involuntary switches include preemption. Neither directly counts jobs.
#[cfg(target_os = "linux")]
pub(super) fn switches() -> Option<std::collections::BTreeMap<String, [u64; 2]>> {
    let mut groups = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir("/proc/self/task").ok()? {
        let status = std::fs::read_to_string(entry.ok()?.path().join("status")).ok()?;
        let value = |key| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(key))
                .map(str::trim)
        };
        let name = value("Name:")?;
        let group = if name.starts_with("rayon-") {
            "rayon"
        } else if name.starts_with("tick-") {
            "tick"
        } else if name.starts_with("tokio-") {
            "tokio"
        } else {
            "other"
        };
        let row = groups.entry(group.to_owned()).or_insert([0u64; 2]);
        row[0] += value("voluntary_ctxt_switches:")?.parse::<u64>().ok()?;
        row[1] += value("nonvoluntary_ctxt_switches:")?.parse::<u64>().ok()?;
    }
    Some(groups)
}

#[cfg(not(target_os = "linux"))]
pub(super) fn switches() -> Option<std::collections::BTreeMap<String, [u64; 2]>> {
    None
}

pub(super) fn difference(
    before: Option<std::collections::BTreeMap<String, [u64; 2]>>,
) -> Option<std::collections::BTreeMap<String, [u64; 2]>> {
    let mut end = switches()?;
    for (name, counts) in before? {
        let row = end.get_mut(&name)?;
        row[0] = row[0].checked_sub(counts[0])?;
        row[1] = row[1].checked_sub(counts[1])?;
    }
    Some(end)
}

/// Sample on the actual thread running each serial region. A blocking
/// worker can change between ticks. A missing reading invalidates the census.
pub(super) fn start_work() {
    use aoe_server::replay::ThreadInstructions;
    use std::{cell::RefCell, sync::atomic::Ordering};
    if rayon::current_num_threads() != 1 {
        return;
    }
    aoe_simulation::parallel_meter::install(|| {
        thread_local! {
            static LOCAL: RefCell<Option<ThreadInstructions>> =
                RefCell::new(ThreadInstructions::open());
        }
        let count = LOCAL.with(|counter| {
            counter
                .borrow_mut()
                .as_mut()
                .and_then(ThreadInstructions::read)
        });
        count.unwrap_or_else(|| {
            MISSING.store(true, Ordering::Relaxed);
            0
        })
    });
}

static MISSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(super) fn serial_work() -> Option<std::collections::BTreeMap<String, serde_json::Value>> {
    use aoe_simulation::parallel_meter;
    parallel_meter::uninstall();
    if rayon::current_num_threads() != 1 || MISSING.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    Some(
        parallel_meter::drain()
            .into_iter()
            .map(|(site, row)| {
                (
                    site,
                    serde_json::json!({
                        "calls": row.calls, "items": row.items,
                        "instructions": row.instructions,
                        "largest_parts": row.largest_task,
                    }),
                )
            })
            .collect(),
    )
}
