//! Instructions counted by Callgrind in a few ticks of every measured window (#1109, step 4b).
//!
//! Wall time on a shared runner is noise; an instruction count is not. A scenario is played once
//! more, at one worker, under `valgrind --tool=callgrind` with instrumentation off. Valgrind runs
//! the code about seven times slower even then, and a counted tick about fifty times slower
//! (measured on a late game, 2026-11-30). So only `slice` ticks of each window are counted, the
//! ticks alone: the observer and the person between them are not. They are `STRIDE` ticks apart.
//! Until 2026-12-26 they lay side by side, two seconds of a game, and caught a burst of work whole
//! or not at all: on one map's late stage `dev` went from 244M to 328M instructions a tick while
//! the 600 ticks of the window took about the same time.
//!
//! Every thread counts (#1109 step 10). The tick does its work on the runtime's blocking threads
//! and the rayon pool, not on the thread that runs the loop. Until 2026-12-03 only the loop's
//! thread counted: Callgrind's collect switch, and the zero and dump client requests, act on the
//! calling thread alone, so the row was the loop's glue (5.2M instructions a tick on the early
//! stage of england, against 69M a tick for the whole play). Now one play per window stops where
//! its slice ends; instrumentation, which every thread shares, is on during the counted ticks
//! only, and the dump at the program's end writes one file per thread. The parent adds them up:
//! every thread, and the loop's thread (Callgrind's thread 1) apart.
use super::BoxError;
use super::plan::Plan;
use super::profile::{Costs, FunctionCost, Profile};
use gungraun::client_requests::callgrind;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};

/// What one window's slice cost, as the report keeps it in `cost.counted`.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Counted {
    /// Ticks counted.
    pub slice_ticks: u64,
    /// Ticks from the first counted one to the last, both included.
    #[serde(default)]
    pub over_ticks: u64,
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
    /// Instructions per tick by phase, every thread (`profile`), when the build had line tables.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phases: Option<BTreeMap<String, u64>>,
    /// Instructions per tick for the highest folded function costs, with line tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<FunctionCost>,
}

/// From one counted tick to the next. Prime to 4, 5, 10 and 20, the beats of the game's recurring
/// work, so that 20 counted ticks meet each beat as often as 20 ticks in a row do.
const STRIDE: u64 = 11;

/// Ticks a slice of `slice` counted ticks spans, from its first to its last.
pub(super) fn span(slice: u64) -> u64 {
    slice
        .checked_sub(1)
        .map_or(0, |further| further * STRIDE + 1)
}

/// The child's side: which ticks it counts. A counted child counts one window: the one whose
/// slice ends where the child stops.
pub(super) struct Slices {
    starts: BTreeSet<u64>,
    slice: u64,
    open: Option<u64>,
    /// Whether to send the client requests: a build without Valgrind's headers panics on one.
    live: bool,
}

impl Slices {
    /// The slice of the window among `from_ticks` that ends at `stop`; `slice` 0 counts nothing.
    pub(super) fn new(from_ticks: impl IntoIterator<Item = u64>, slice: u64, stop: u64) -> Self {
        Self {
            starts: from_ticks
                .into_iter()
                .filter(|from| slice > 0 && from + span(slice) == stop)
                .collect(),
            slice,
            open: None,
            live: true,
        }
    }

    /// Whether a slice opens at tick `n`: the caller then notes the units alive, read before
    /// anything is counted.
    pub(super) fn opens(&self, n: u64) -> bool {
        self.open.is_none() && self.starts.contains(&(n - 1))
    }

    /// Whether tick `n` of the open slice is one that counts.
    fn counts(&self, n: u64) -> bool {
        self.open
            .is_some_and(|from| (n - 1 - from).is_multiple_of(STRIDE))
    }

    /// Before tick `n`: a slice may open; for a tick that counts, instrumentation, which every
    /// thread shares, goes on.
    pub(super) fn before(&mut self, n: u64) {
        if self.opens(n) {
            self.open = Some(n - 1);
        }
        if self.counts(n) && self.live {
            callgrind::start_instrumentation();
        }
    }

    /// After tick `n`: instrumentation goes off, so what runs between two ticks is not counted.
    pub(super) fn after(&mut self, n: u64) {
        let Some(from) = self.open else {
            return;
        };
        if self.counts(n) && self.live {
            callgrind::stop_instrumentation();
        }
        if n == from + span(self.slice) {
            self.open = None;
        }
    }
}

/// Ticks a counted play lets the AIs think again after a restore, before its slice: they start
/// from what their players own, and what they thought is not saved.
pub(super) const RESETTLE: u64 = 200;

/// Where the native child that wrote `out` put the snapshot at tick `from`.
pub(super) fn snapshot_file(out: &Path, from: u64) -> std::path::PathBuf {
    let stem = out
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("child");
    out.with_file_name(format!("{stem}-w{from}.snapshot"))
}

/// The file beside a counted child's report where it notes the units alive when its slice began.
pub(super) fn units_file(child_out: &Path) -> std::path::PathBuf {
    child_out.with_extension("units")
}

/// The total of one Callgrind output file: its `totals:` line. A thread's file at the program's
/// end says `summary: 0` before it, so `summary:` counts only when no `totals:` is there.
pub(super) fn parse(text: &str) -> Option<u64> {
    let number = |prefix: &str| {
        text.lines()
            .filter_map(|line| line.strip_prefix(prefix))
            .find_map(|rest| rest.split_whitespace().next()?.parse().ok())
    };
    number("totals:").or_else(|| number("summary:"))
}

/// One window's slice.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Slice {
    /// Every thread.
    pub all: u64,
    /// The thread that runs the loop (Callgrind's thread 1).
    pub main: u64,
    /// Units alive when the slice began.
    pub units: u64,
    /// Folded instructions by phase and by function across every thread.
    pub profile: Option<Profile>,
}

/// Callgrind's thread number of an output file, the digits after its last `-`; 1 when the run
/// did not separate threads.
fn thread_of(file: &str) -> u64 {
    file.rsplit_once('-')
        .and_then(|(_, thread)| thread.parse().ok())
        .unwrap_or(1)
}

/// Adds one thread's output file (`file`, its `text`) to `slice`.
pub(super) fn add(slice: &mut Slice, file: &str, text: &str) {
    let Some(total) = parse(text) else {
        return;
    };
    slice.all += total;
    if thread_of(file) == 1 {
        slice.main += total;
    }
}

/// The first ticks of the windows that are counted: every window but `whole`, once per tick.
pub(super) fn counted_starts<'a>(
    windows: impl IntoIterator<Item = (&'a str, u64)>,
) -> BTreeSet<u64> {
    windows
        .into_iter()
        .filter(|(id, _)| *id != WHOLE)
        .map(|(_, from)| from)
        .collect()
}

/// The window that is never counted.
const WHOLE: &str = "whole";

/// Plays `plan` at one worker under Callgrind once per window, each play stopping where its
/// window's slice ends and counting that slice, every thread: the counts and the units alive at
/// each slice's start, by the window's first tick. Files are named from `prefix` in `directory`.
pub(super) fn run(
    plan: &Plan,
    slice: u64,
    directory: &Path,
    prefix: &str,
) -> Result<BTreeMap<u64, Slice>, BoxError> {
    let scenario = super::scenarios::find(&plan.scenario)?;
    let mut counts = BTreeMap::new();
    // Two windows that start on the same tick share one count: one play. `whole` is not counted:
    // its slice is the first ticks of the game, which in a game laid from a list is its start-up
    // (route planners, region chunks and caches filling: 4.0G instructions a tick on england's
    // early stage, against 112M after the settle), not a tick of the game.
    let starts = counted_starts(
        scenario
            .spans_for(plan.ticks)
            .iter()
            .map(|span| (span.id, span.from)),
    );
    for from in starts {
        let stop = from + span(slice);
        if stop > plan.ticks {
            continue;
        }
        let name = format!("{prefix}w{from}-callgrind.out");
        let out = directory.join(format!("{prefix}w{from}-counted.json"));
        // A window with a snapshot of its first tick (the first one-worker native play wrote it)
        // is counted from the restored game: replaying the lead-in under Valgrind took over half
        // an hour on the late stage.
        let native = directory.join(format!("{}-run-0-workers-1.json", plan.scenario));
        let snapshot = Some(snapshot_file(&native, from)).filter(|path| path.exists());
        let plan = Plan {
            workers: 1,
            count_slice: slice,
            ticks: if snapshot.is_some() {
                RESETTLE + span(slice)
            } else {
                stop
            },
            snapshot_in: snapshot,
            ..plan.clone()
        };
        // Instrumentation is global: on only during the counted ticks. Collection is on in
        // every thread; the dump at the end of the program writes one file per thread.
        let status = Command::new("valgrind")
            .args([
                "--tool=callgrind",
                "--instr-atstart=no",
                "--collect-atstart=yes",
                "--separate-threads=yes",
                &format!("--callgrind-out-file={}", directory.join(&name).display()),
            ])
            .arg(std::env::current_exe()?)
            .args(plan.child_args(&out))
            .status()?;
        if !status.success() {
            return Err(format!(
                "game-score: the counted child of {} (window from tick {from}) failed: {status}",
                plan.scenario
            )
            .into());
        }
        let mut costs = Costs::default();
        let mut counted = Slice {
            units: fs::read_to_string(units_file(&out))?.trim().parse()?,
            ..Slice::default()
        };
        for entry in fs::read_dir(directory)? {
            let path = entry?.path();
            let Some(file) = path.file_name().and_then(|file| file.to_str()) else {
                continue;
            };
            if file.starts_with(&name) {
                let text = fs::read_to_string(&path)?;
                add(&mut counted, file, &text);
                costs.add(&text);
                fs::remove_file(&path)?;
            }
        }
        counted.profile = costs.profile();
        counts.insert(from, counted);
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
        for entry in fs::read_dir(directory)? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "snapshot")
            {
                fs::remove_file(path)?;
            }
        }
        let Some(first) = one.runs.first_mut() else {
            continue;
        };
        for window in first.windows.iter_mut().filter(|window| window.id != WHOLE) {
            let Some(counted) = counts.get(&window.from_tick) else {
                continue;
            };
            let ticks = slice.max(1);
            let per_tick = counted.all / ticks;
            let (phases, functions) = counted
                .profile
                .as_ref()
                .map(|profile| profile.per_tick(ticks))
                .map(|profile| (Some(profile.phases), profile.functions))
                .unwrap_or_default();
            window.cost.counted = Some(Counted {
                slice_ticks: ticks,
                over_ticks: span(ticks),
                instructions: counted.all,
                per_tick,
                per_tick_main: Some(counted.main / ticks),
                per_tick_per_unit: per_tick.checked_div(counted.units),
                phases,
                functions,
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
    fn each_thread_file_adds_to_the_window_the_loop_thread_apart() {
        let text = "version: 1\ncreator: callgrind-3.19.0\ndesc: Trigger: Program termination\n\npositions: line\nevents: Ir\nsummary: 0\n\nfn=main\n0 5\ntotals: 123456\n";
        assert_eq!(parse(text), Some(123_456));
        assert_eq!(parse("desc: I1 cache: \n"), None);
        let mut slice = Slice::default();
        add(&mut slice, "stage-early-w0-callgrind.out-01", text);
        add(&mut slice, "stage-early-w0-callgrind.out-03", text);
        add(&mut slice, "stage-early-w0-callgrind.out-12", text);
        assert_eq!(slice.all, 3 * 123_456);
        assert_eq!(slice.main, 123_456, "only thread 1 is the loop's");
    }

    #[test]
    fn a_counted_play_from_a_snapshot_counts_the_slice_after_the_re_settle() {
        let path = snapshot_file(Path::new("/c/stage-late-run-0-workers-1.json"), 1200);
        assert_eq!(
            path,
            Path::new("/c/stage-late-run-0-workers-1-w1200.snapshot")
        );
        let stop = RESETTLE + span(20);
        assert_eq!(
            Slices::new([stop - span(20)], 20, stop).starts,
            BTreeSet::from([RESETTLE])
        );
    }

    #[test]
    fn whole_is_never_counted_and_a_shared_start_is_played_once() {
        let starts = counted_starts([
            ("whole", 0),
            ("early", 0),
            ("measure", 1200),
            ("late", 1200),
        ]);
        assert_eq!(starts, BTreeSet::from([0, 1200]));
        assert!(counted_starts([("whole", 0), ("measure", 1200)]).contains(&1200));
        assert!(!counted_starts([("whole", 0), ("measure", 1200)]).contains(&0));
    }

    #[test]
    fn a_child_counts_only_the_window_whose_slice_ends_where_it_stops() {
        assert!(Slices::new([0, 600], 0, 20).starts.is_empty());
        assert_eq!(Slices::new([0, 600], 20, 810).starts, BTreeSet::from([600]));
        assert_eq!(Slices::new([0, 600], 20, 210).starts, BTreeSet::from([0]));
        assert!(Slices::new([0, 600], 20, 1800).starts.is_empty());
    }

    #[test]
    fn a_slice_opens_at_its_window_first_tick_and_closes_after_its_last_counted_one() {
        // Outside Valgrind the client requests do nothing: the sequence alone is checked.
        let mut slices = Slices {
            live: false,
            ..Slices::new([0, 600], 20, 810)
        };
        assert!(!slices.opens(1), "window 0 is another child's");
        assert!(slices.opens(601));
        let mut counted = Vec::new();
        for n in 601..=810 {
            slices.before(n);
            assert_eq!(slices.open, Some(600), "tick {n}");
            if slices.counts(n) {
                counted.push(n);
            }
            slices.after(n);
        }
        assert!(slices.open.is_none(), "closed after the last counted tick");
        assert!(!slices.opens(811));
        assert_eq!(counted.len(), 20);
        assert_eq!((counted[0], counted[1], counted[19]), (601, 612, 810));
    }

    #[test]
    fn the_counted_ticks_meet_every_beat_of_the_game_equally_often() {
        for beat in [2, 4, 5, 10, 20] {
            let mut met = vec![0; beat as usize];
            for nth in 0..20 {
                met[(nth * STRIDE % beat) as usize] += 1;
            }
            assert!(met.iter().all(|&n| n == 20 / beat), "beat {beat}: {met:?}");
        }
    }

    #[test]
    fn a_slice_spans_its_ticks_and_the_steps_between_them() {
        assert_eq!((span(0), span(1), span(2), span(20)), (0, 1, 12, 210));
    }
}
