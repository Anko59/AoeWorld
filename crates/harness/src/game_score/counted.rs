//! Instructions counted by Callgrind in a short slice of every measured window (#1109, step 4b).
//!
//! Wall time on a shared runner is noise; an instruction count is not. A scenario is played once
//! more, at one worker, under `valgrind --tool=callgrind` with counting off. Valgrind runs the code
//! about seven times slower even then, and a counted tick about fifty times slower (measured on a
//! late game, 2026-11-30). So only the first `slice` ticks of each window are counted, the ticks
//! alone: the observer and the person between them are not. At the end of a slice the child dumps
//! the count under the window's first tick, and the parent reads the dumps back.
use super::BoxError;
use super::plan::Plan;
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
    pub instructions: u64,
    pub per_tick: u64,
    /// Per tick and per unit alive at the end of the window: "the game does more" divided out.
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
        }
    }

    /// Before tick `n`: a slice may open; counting is on for the tick if one is open.
    pub(super) fn before(&mut self, n: u64) {
        if self.open.is_none() && self.starts.contains(&(n - 1)) {
            self.open = Some(n - 1);
            gungraun::client_requests::callgrind::start_instrumentation();
            gungraun::client_requests::callgrind::zero_stats();
        }
        if self.open.is_some() {
            gungraun::client_requests::callgrind::toggle_collect();
        }
    }

    /// After tick `n`: counting goes off, and the slice is dumped when it is complete.
    pub(super) fn after(&mut self, n: u64) {
        let Some(from) = self.open else {
            return;
        };
        gungraun::client_requests::callgrind::toggle_collect();
        if n == from + self.slice {
            if let Ok(name) = CString::new(format!("window-{from}")) {
                gungraun::client_requests::callgrind::dump_stats_at(name);
            }
            gungraun::client_requests::callgrind::stop_instrumentation();
            self.open = None;
        }
    }
}

/// The window's first tick and its count, from one dump file.
pub(super) fn parse(text: &str) -> Option<(u64, u64)> {
    let mut from = None;
    let mut total = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("desc: Trigger: Client Request: window-") {
            from = rest.trim().parse().ok();
        } else if let Some(rest) = line
            .strip_prefix("totals:")
            .or_else(|| line.strip_prefix("summary:"))
        {
            total = rest.split_whitespace().next().and_then(|n| n.parse().ok());
        }
    }
    Some((from?, total?))
}

/// Plays `plan` at one worker under Callgrind, counting `slice` ticks from each window's start;
/// the counts by the window's first tick. Dumps are named from `prefix` in `directory`.
pub(super) fn run(
    plan: &Plan,
    slice: u64,
    directory: &Path,
    prefix: &str,
) -> Result<BTreeMap<u64, u64>, BoxError> {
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
            "--collect-atstart=no",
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
        let dump = path
            .file_name()
            .and_then(|file| file.to_str())
            .is_some_and(|file| file.starts_with(&format!("{name}.")));
        if dump && let Some((from, total)) = parse(&fs::read_to_string(&path)?) {
            counts.insert(from, total);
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
            let Some(&instructions) = counts.get(&window.from_tick) else {
                continue;
            };
            let ticks = slice.min(window.to_tick - window.from_tick).max(1);
            let per_tick = instructions / ticks;
            window.cost.counted = Some(Counted {
                slice_ticks: ticks,
                instructions,
                per_tick,
                per_tick_per_unit: per_tick.checked_div(window.service.size.units),
                again: again
                    .as_ref()
                    .and_then(|again| again.get(&window.from_tick).copied()),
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
        let text = "version: 1\ncreator: callgrind-3.19.0\ncmd: x\npart: 2\n\ndesc: I1 cache: \ndesc: Timerange: Basic block 1 - 2\ndesc: Trigger: Client Request: window-600\n\npositions: line\nevents: Ir\nsummary: 123456\n\nfn=main\n0 5\ntotals: 123456\n";
        assert_eq!(parse(text), Some((600, 123_456)));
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
}
