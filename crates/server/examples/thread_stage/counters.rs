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

type Groups = std::collections::BTreeMap<String, [u64; 2]>;

#[derive(Default)]
pub(super) struct Scheduling {
    tasks: std::collections::BTreeSet<std::ffi::OsString>,
    pub(super) switches: Option<Groups>,
    pub(super) run_ns: Option<Groups>,
}

impl Scheduling {
    pub(super) fn difference(self) -> Self {
        let end = scheduling();
        // A task which exited would silently undercount a whole pool.
        if !self.tasks.is_subset(&end.tasks) {
            return Self::default();
        }
        Self {
            tasks: end.tasks,
            switches: difference(self.switches, end.switches),
            run_ns: difference(self.run_ns, end.run_ns),
        }
    }
}

/// Sample outside the timed interval. Voluntary switches include parking,
/// involuntary switches include preemption. Neither directly counts jobs.
/// A missing schedstat must not invalidate an available switch count.
pub(super) fn scheduling() -> Scheduling {
    #[cfg(target_os = "linux")]
    return read_scheduling().unwrap_or_default();
    #[cfg(not(target_os = "linux"))]
    Scheduling::default()
}

#[cfg(target_os = "linux")]
fn read_scheduling() -> Option<Scheduling> {
    let mut tasks = std::collections::BTreeSet::new();
    let mut groups = Groups::new();
    let mut run_ns = Some(Groups::new());
    for entry in std::fs::read_dir("/proc/self/task").ok()? {
        let entry = entry.ok()?;
        tasks.insert(entry.file_name());
        let task = entry.path();
        let status = std::fs::read_to_string(task.join("status")).ok()?;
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
        let row = groups.entry(group.to_owned()).or_default();
        row[0] += value("voluntary_ctxt_switches:")?.parse::<u64>().ok()?;
        row[1] += value("nonvoluntary_ctxt_switches:")?.parse::<u64>().ok()?;
        run_ns = run_ns.and_then(|mut totals| {
            let raw = std::fs::read_to_string(task.join("schedstat")).ok()?;
            let mut fields = raw.split_ascii_whitespace();
            let row = totals.entry(group.to_owned()).or_default();
            row[0] += fields.next()?.parse::<u64>().ok()?;
            row[1] += fields.next()?.parse::<u64>().ok()?;
            Some(totals)
        });
    }
    Some(Scheduling {
        tasks,
        switches: Some(groups),
        run_ns,
    })
}

fn difference(before: Option<Groups>, end: Option<Groups>) -> Option<Groups> {
    let mut end = end?;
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
