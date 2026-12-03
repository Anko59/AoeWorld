//! Instructions counted by Callgrind in a short slice of every measured window (#1109, step 4b).
//!
//! Wall time on a shared runner is noise; an instruction count is not. A scenario is played once
//! more, at one worker, under `valgrind --tool=callgrind` with instrumentation off. Valgrind runs
//! the code about seven times slower even then, and a counted tick about fifty times slower
//! (measured on a late game, 2026-11-30). So only the first `slice` ticks of each window are
//! counted, the ticks alone: the observer and the person between them are not.
//!
//! Every thread counts (#1109 step 10). The tick does its work on the runtime's blocking threads
//! and the rayon pool, not on the thread that runs the loop: until 2026-12-03 only the loop's
//! thread counted (Callgrind's collect switch is per thread), so the row was the loop's glue. Now
//! the counters of every thread are zeroed before each counted tick and dumped after it, one file
//! per thread (`--separate-threads=yes`); what runs between two ticks is zeroed with the next. The
//! parent adds the dumps up by window: every thread, and the loop's thread (Callgrind's thread 1)
//! apart.
use super::BoxError;
use super::plan::Plan;
use gungraun::client_requests::callgrind;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CString,
    fs,
    path::Path,
    process::Command,
};

/// What one window's slice cost, as the report keeps it in `cost.counted`.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Counted {
    /// Ticks counted, from the window's first.
    pub slice_ticks: u64,
    /// Every thread.
    pub instructions: u64,
    pub per_tick: u64,
    /// The thread that runs the loop only: what the row counted until 2026-12-03.
    #[serde(default)]
    pub per_tick_main: Option<u64>,
    /// Per tick and per unit alive when the slice began: "the game does more" divided out.
    pub per_tick_per_unit: Option<u64>,
    /// The same slice counted in a second, separate play, when the run asked for one: the proof
    /// that a count repeats.
    pub again: Option<u64>,
}

/// The child's side: which ticks open and close a slice.
pub(super) struct Slices {
    starts: BTreeSet<u64>,
    slice: u64,
    open: Option<u64>,
    /// Units alive when the open slice began, named in its dump.
    units: u64,
    /// Whether to send the client requests: a build without Valgrind's headers panics on one.
    live: bool,
}

impl Slices {
    /// The slices of windows starting at `from_ticks`; `slice` 0 counts nothing.
    pub(super) fn new(from_ticks: impl IntoIterator<Item = u64>, slice: u64) -> Self {
        Self {
            starts: if slice == 0 {
                BTreeSet::new()
            } else {
                from_ticks.into_iter().collect()
            },
            slice,
            open: None,
            units: 0,
            live: true,
        }
    }

    /// Whether a slice opens at tick `n`: the caller then gives the units alive, read before
    /// anything is counted.
    pub(super) fn opens(&self, n: u64) -> bool {
        self.open.is_none() && self.starts.contains(&(n - 1))
    }

    pub(super) fn units(&mut self, units: u64) {
        self.units = units;
    }

    /// Before tick `n`: a slice may open; every thread's counters start from zero for the tick.
    pub(super) fn before(&mut self, n: u64) {
        if self.opens(n) {
            self.open = Some(n - 1);
            if self.live {
                callgrind::start_instrumentation();
            }
        }
        if self.open.is_some() && self.live {
            callgrind::zero_stats();
        }
    }

    /// After tick `n`: the tick's counts of every thread are dumped, and instrumentation goes off
    /// when the slice is complete.
    pub(super) fn after(&mut self, n: u64) {
        let Some(from) = self.open else {
            return;
        };
        if self.live
            && let Ok(name) = CString::new(format!("window-{from}-units-{}-tick-{n}", self.units))
        {
            callgrind::dump_stats_at(name);
        }
        if n == from + self.slice {
            if self.live {
                callgrind::stop_instrumentation();
            }
            self.open = None;
        }
    }
}

/// The window's first tick, one thread's count of one tick and the units alive when the slice
/// began, from one dump.
pub(super) fn parse(text: &str) -> Option<(u64, u64, u64)> {
    let mut named = None;
    let mut total = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("desc: Trigger: Client Request: window-") {
            let (from, rest) = rest.trim().split_once("-units-")?;
            let units = rest.split_once("-tick-").map_or(rest, |(units, _)| units);
            named = Some((from.parse().ok()?, units.parse().ok()?));
        } else if let Some(rest) = line
            .strip_prefix("totals:")
            .or_else(|| line.strip_prefix("summary:"))
        {
            total = rest.split_whitespace().next().and_then(|n| n.parse().ok());
        }
    }
    let (from, units) = named?;
    Some((from, total?, units))
}

/// One window's slice, added up over its ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Slice {
    /// Every thread.
    pub all: u64,
    /// The thread that runs the loop (Callgrind's thread 1).
    pub main: u64,
    /// Units alive when the slice began.
    pub units: u64,
}

/// Callgrind's thread number of a dump file, the digits after its last `-`; 1 when the run did
/// not separate threads.
fn thread_of(file: &str) -> u64 {
    file.rsplit_once('-')
        .and_then(|(_, thread)| thread.parse().ok())
        .unwrap_or(1)
}

/// Adds one dump (`file`, its `text`) to the slices.
pub(super) fn add(slices: &mut BTreeMap<u64, Slice>, file: &str, text: &str) {
    let Some((from, total, units)) = parse(text) else {
        return;
    };
    let slice = slices.entry(from).or_default();
    slice.all += total;
    if thread_of(file) == 1 {
        slice.main += total;
    }
    slice.units = units;
}

/// Plays `plan` at one worker under Callgrind, counting `slice` ticks from each window's start:
/// the counts and the units alive at each slice's start, by the window's first tick. Dumps are
/// named from `prefix` in `directory`.
pub(super) fn run(
    plan: &Plan,
    slice: u64,
    directory: &Path,
    prefix: &str,
) -> Result<BTreeMap<u64, Slice>, BoxError> {
    let base = directory.join(format!("{prefix}callgrind.out"));
    let scenario = super::scenarios::find(&plan.scenario)?;
    // The play stops after the last slice: what follows would only be slow and is not counted.
    let last = scenario
        .spans_for(plan.ticks)
        .iter()
        .map(|span| span.from + slice)
        .max()
        .unwrap_or(plan.ticks);
    let plan = Plan {
        workers: 1,
        count_slice: slice,
        ticks: last.min(plan.ticks),
        ..plan.clone()
    };
    let status = Command::new("valgrind")
        .args([
            "--tool=callgrind",
            "--instr-atstart=no",
            "--collect-atstart=yes",
            "--separate-threads=yes",
            &format!("--callgrind-out-file={}", base.display()),
        ])
        .arg(std::env::current_exe()?)
        .args(plan.child_args(&directory.join(format!("{prefix}counted.json"))))
        .status()?;
    if !status.success() {
        return Err(format!(
            "game-score: the counted child of {} failed: {status}",
            plan.scenario
        )
        .into());
    }
    let name = base
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    let mut counts = BTreeMap::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let Some(file) = path.file_name().and_then(|file| file.to_str()) else {
            continue;
        };
        if file.starts_with(&format!("{name}.")) {
            add(&mut counts, file, &fs::read_to_string(&path)?);
            // A dump per tick and thread: read once, it is not kept.
            fs::remove_file(&path)?;
        }
    }
    Ok(counts)
}

/// Counts every scenario of `played` (twice when `twice`) and keeps the counts in the windows of
/// its first run, which the report reads.
pub(super) fn count(
    played: &mut [super::report::Played],
    slice: u64,
    twice: bool,
    directory: &Path,
) -> Result<(), BoxError> {
    for one in played.iter_mut() {
        let prefix = format!("{}-", one.scenario.id);
        let counts = run(&one.plan, slice, directory, &prefix)?;
        let again = if twice {
            Some(run(
                &one.plan,
                slice,
                directory,
                &format!("{prefix}again-"),
            )?)
        } else {
            None
        };
        let Some(first) = one.runs.first_mut() else {
            continue;
        };
        for window in &mut first.windows {
            let Some(&counted) = counts.get(&window.from_tick) else {
                continue;
            };
            let ticks = slice.min(window.to_tick - window.from_tick).max(1);
            let per_tick = counted.all / ticks;
            window.cost.counted = Some(Counted {
                slice_ticks: ticks,
                instructions: counted.all,
                per_tick,
                per_tick_main: Some(counted.main / ticks),
                per_tick_per_unit: per_tick.checked_div(counted.units),
                again: again
                    .as_ref()
                    .and_then(|again| again.get(&window.from_tick).map(|counted| counted.all)),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dump_names_its_window_and_its_total() {
        let text = "version: 1\ncreator: callgrind-3.19.0\ncmd: x\npart: 2\n\ndesc: I1 cache: \ndesc: Timerange: Basic block 1 - 2\ndesc: Trigger: Client Request: window-600-units-9600-tick-601\n\npositions: line\nevents: Ir\nsummary: 123456\n\nfn=main\n0 5\ntotals: 123456\n";
        assert_eq!(parse(text), Some((600, 123_456, 9_600)));
        // Each tick of each thread is its own dump: the window adds them up, the loop's thread
        // (Callgrind's thread 1) apart.
        let mut slices = BTreeMap::new();
        add(&mut slices, "x-callgrind.out.1-01", text);
        add(&mut slices, "x-callgrind.out.1-03", text);
        add(&mut slices, "x-callgrind.out.2-01", text);
        assert_eq!(
            slices[&600],
            Slice {
                all: 3 * 123_456,
                main: 2 * 123_456,
                units: 9_600
            }
        );
        assert_eq!(
            parse("desc: Trigger: Program termination\ntotals: 7\n"),
            None
        );
    }

    #[test]
    fn no_slice_counts_nothing() {
        let mut slices = Slices::new([0, 600], 0);
        slices.before(601);
        assert!(slices.open.is_none());
        let mut slices = Slices::new([600], 20);
        slices.before(600);
        assert!(
            slices.open.is_none(),
            "tick 600 belongs to the window before"
        );
    }

    #[test]
    fn a_slice_opens_at_its_window_first_tick_and_closes_after_its_length() {
        // Outside Valgrind the client requests do nothing: the sequence alone is checked.
        let mut slices = Slices {
            live: false,
            ..Slices::new([0, 600], 20)
        };
        assert!(slices.opens(1));
        slices.units(400);
        for n in 1..=20 {
            slices.before(n);
            assert_eq!(slices.open, Some(0), "tick {n}");
            slices.after(n);
        }
        assert!(slices.open.is_none(), "closed after 20 ticks");
        assert!(!slices.opens(21));
        assert!(slices.opens(601));
        slices.before(601);
        assert_eq!(slices.open, Some(600));
    }
}
