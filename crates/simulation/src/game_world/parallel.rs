//! Fork-join helpers for the deterministic parallel tick. Every helper's
//! result is independent of the thread count: tasks are pure over a snapshot
//! (`par_map`) or own disjoint data (`par_each_mut`). WebAssembly has no
//! threads and runs the same code in order.

#[cfg(not(target_arch = "wasm32"))]
pub mod dispatch;
#[cfg(not(target_arch = "wasm32"))]
pub mod meter;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn background_available() -> bool {
    // The metered runner executes each task locally to count all its work.
    rayon::current_num_threads() > 1 && meter::reader().is_none()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use rayon::join;

#[cfg(target_arch = "wasm32")]
pub(crate) fn join<A, B>(a: impl FnOnce() -> A, b: impl FnOnce() -> B) -> (A, B) {
    (a(), b())
}

/// Movers (or other items) per work unit. A fixed constant: it only sets the
/// task granularity, never a result.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const SHARD: usize = 128;

/// `f(0..count)` collected in index order.
#[cfg(not(target_arch = "wasm32"))]
#[track_caller]
pub(crate) fn par_map_into<T: Send>(
    count: usize,
    out: &mut Vec<T>,
    f: impl Fn(usize) -> T + Sync + Send,
) {
    use rayon::prelude::*;
    if let Some(read) = meter::reader() {
        let mut region = meter::Region::begin(
            read,
            std::panic::Location::caller(),
            count,
            count < 2 * SHARD,
        );
        out.clear();
        for low in (0..count).step_by(SHARD) {
            region.task(|| out.extend((low..(low + SHARD).min(count)).map(&f)));
        }
        region.end();
        return;
    }
    if count < 2 * SHARD || rayon::current_num_threads() == 1 {
        out.clear();
        out.extend((0..count).map(f));
        return;
    }
    (0..count)
        .into_par_iter()
        .with_min_len(SHARD)
        .map(f)
        .collect_into_vec(out);
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn par_map_into<T: Send>(
    count: usize,
    out: &mut Vec<T>,
    f: impl Fn(usize) -> T + Sync + Send,
) {
    out.clear();
    out.extend((0..count).map(f));
}

/// Runs `f` on every item, each on its own task.
#[cfg(not(target_arch = "wasm32"))]
#[track_caller]
pub(crate) fn par_each_mut<T: Send>(items: &mut [T], f: impl Fn(&mut T) + Sync + Send) {
    use rayon::prelude::*;
    if let Some(read) = meter::reader() {
        let mut region = meter::Region::begin(
            read,
            std::panic::Location::caller(),
            items.len(),
            items.len() < 2,
        );
        items.iter_mut().for_each(|item| region.task(|| f(item)));
        region.end();
        return;
    }
    if rayon::current_num_threads() == 1 {
        items.iter_mut().for_each(f);
    } else {
        items.par_iter_mut().for_each(f);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn par_each_mut<T: Send>(items: &mut [T], f: impl Fn(&mut T) + Sync + Send) {
    items.iter_mut().for_each(f);
}

/// `f` of every item, collected in item order.
#[cfg(not(target_arch = "wasm32"))]
#[track_caller]
pub(crate) fn par_map_each<T: Sync, R: Send>(
    items: &[T],
    f: impl Fn(&T) -> R + Sync + Send,
) -> Vec<R> {
    use rayon::prelude::*;
    if let Some(read) = meter::reader() {
        let mut region = meter::Region::begin(
            read,
            std::panic::Location::caller(),
            items.len(),
            items.len() < 2,
        );
        let out = items.iter().map(|item| region.task(|| f(item))).collect();
        region.end();
        return out;
    }
    if rayon::current_num_threads() == 1 {
        return items.iter().map(f).collect();
    }
    items.par_iter().map(f).collect()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn par_map_each<T: Sync, R: Send>(
    items: &[T],
    f: impl Fn(&T) -> R + Sync + Send,
) -> Vec<R> {
    items.iter().map(f).collect()
}

/// A small number per worker thread, for diagnostics kept per worker.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn worker_slot() -> usize {
    rayon::current_thread_index().map_or(0, |index| index + 1)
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
            rayon::current_num_threads()
        }
        #[cfg(target_arch = "wasm32")]
        {
            1
        }
    }
}
