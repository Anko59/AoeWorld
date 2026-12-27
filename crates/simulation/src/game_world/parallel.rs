//! Fork-join helpers for the deterministic parallel tick. Every helper's
//! result is independent of the thread count: tasks are pure over a snapshot
//! (`par_map`) or own disjoint data (`par_each_mut`). WebAssembly has no
//! threads and runs the same code in order.

#[cfg(not(target_arch = "wasm32"))]
pub mod dispatch;
#[cfg(not(target_arch = "wasm32"))]
pub mod meter;

#[cfg(not(target_arch = "wasm32"))]
mod team;
#[cfg(not(target_arch = "wasm32"))]
pub mod workers;

#[cfg(not(target_arch = "wasm32"))]
#[track_caller]
pub(crate) fn speculate(work: impl FnOnce() + Send + 'static) {
    if meter::reader().is_none() {
        team::speculate(work);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use workers::join;

#[cfg(target_arch = "wasm32")]
pub(crate) fn join<A, B>(_: bool, a: impl FnOnce() -> A, b: impl FnOnce() -> B) -> (A, B) {
    (a(), b())
}

/// Movers (or other items) per work unit. A fixed constant: it only sets the
/// task granularity, never a result.
pub(crate) const SHARD: usize = 128;

/// `f(0..count)` collected in index order.
#[track_caller]
pub(crate) fn par_map_into<T: Send>(
    count: usize,
    out: &mut Vec<T>,
    f: impl Fn(usize) -> T + Sync + Send,
) {
    par_map_into_with_grain(count, SHARD, out, f);
}

/// Reuse the output buffer across rounds, including rounds of expensive
/// decisions that can pay for a helper with fewer than SHARD items.
#[cfg(not(target_arch = "wasm32"))]
#[track_caller]
pub(crate) fn par_map_into_with_grain<T: Send>(
    count: usize,
    grain: usize,
    out: &mut Vec<T>,
    f: impl Fn(usize) -> T + Sync + Send,
) {
    use rayon::prelude::*;
    let small = count < 2 * grain;
    if let Some(read) = meter::reader() {
        let mut region = meter::Region::begin(read, std::panic::Location::caller(), count, small);
        out.clear();
        for low in (0..count).step_by(grain) {
            region.task(|| out.extend((low..(low + grain).min(count)).map(&f)));
        }
        region.end();
        return;
    }
    if small || team::width() == 1 {
        dispatch::record(std::panic::Location::caller(), count, 0);
        out.clear();
        out.extend((0..count).map(f));
        return;
    }
    workers::collect_into((0..count).into_par_iter().map(f), grain, out);
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn par_map_into_with_grain<T: Send>(
    count: usize,
    _: usize,
    out: &mut Vec<T>,
    f: impl Fn(usize) -> T + Sync + Send,
) {
    out.clear();
    out.extend((0..count).map(f));
}

/// Long independent tasks, such as route searches.
#[track_caller]
pub(crate) fn par_each_mut<T: Send>(items: &mut [T], f: impl Fn(&mut T) + Sync + Send) {
    par_each_mut_with_grain(items, 1, f);
}

#[cfg(not(target_arch = "wasm32"))]
#[track_caller]
pub(crate) fn par_each_mut_with_grain<T: Send>(
    items: &mut [T],
    grain: usize,
    f: impl Fn(&mut T) + Sync + Send,
) {
    use rayon::prelude::*;
    let small = items.len() < 2 * grain;
    if let Some(read) = meter::reader() {
        let mut region =
            meter::Region::begin(read, std::panic::Location::caller(), items.len(), small);
        for part in items.chunks_mut(grain) {
            region.task(|| part.iter_mut().for_each(&f));
        }
        region.end();
        return;
    }
    if small || team::width() == 1 {
        dispatch::record(std::panic::Location::caller(), items.len(), 0);
        items.iter_mut().for_each(f);
    } else {
        workers::collect(items.par_iter_mut().map(f), grain);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn par_each_mut_with_grain<T: Send>(
    items: &mut [T],
    _: usize,
    f: impl Fn(&mut T) + Sync + Send,
) {
    items.iter_mut().for_each(f);
}

/// The common case is a group or a chunk of records. A scan of individual
/// units needs a longer run per participant; independent route searches can
/// pay for a helper even when there are only two.
#[track_caller]
pub(crate) fn par_map_each<T: Sync, R: Send>(
    items: &[T],
    f: impl Fn(&T) -> R + Sync + Send,
) -> Vec<R> {
    map_with_grain(items, 4, f)
}

/// A short verdict per formation, such as whether it can sit out.
/// These checks often return before visiting any member. Give each
/// participant a longer run than for steering or a route search.
#[track_caller]
pub(crate) fn check_groups<T: Sync, R: Send>(
    items: &[T],
    f: impl Fn(&T) -> R + Sync + Send,
) -> Vec<R> {
    map_with_grain(items, 32, f)
}

#[track_caller]
pub(crate) fn scan<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync + Send) -> Vec<R> {
    // Individual lookups on a fast path cost much less than a movement
    // proposal, even when both visit the same number of units.
    map_with_grain(items, 512, f)
}

#[cfg(not(target_arch = "wasm32"))]
#[track_caller]
pub(crate) fn map_with_grain<T: Sync, R: Send>(
    items: &[T],
    grain: usize,
    f: impl Fn(&T) -> R + Sync + Send,
) -> Vec<R> {
    use rayon::prelude::*;
    let small = items.len() < 2 * grain;
    if let Some(read) = meter::reader() {
        let mut region =
            meter::Region::begin(read, std::panic::Location::caller(), items.len(), small);
        let out = items.iter().map(|item| region.task(|| f(item))).collect();
        region.end();
        return out;
    }
    if small || team::width() == 1 {
        dispatch::record(std::panic::Location::caller(), items.len(), 0);
        return items.iter().map(f).collect();
    }
    workers::collect(items.par_iter().map(f), grain)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn map_with_grain<T: Sync, R: Send>(
    items: &[T],
    _: usize,
    f: impl Fn(&T) -> R + Sync + Send,
) -> Vec<R> {
    items.iter().map(f).collect()
}

/// A small number per worker thread, for diagnostics kept per worker.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn worker_slot() -> usize {
    team::slot()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn worker_slot() -> usize {
    0
}

impl crate::GameWorld {
    /// Diagnostic pool size; timing reports distinguish quota from workers.
    pub fn movement_worker_count(&self) -> usize {
        #[cfg(not(target_arch = "wasm32"))]
        {
            team::width()
        }
        #[cfg(target_arch = "wasm32")]
        {
            1
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
mod tests;
