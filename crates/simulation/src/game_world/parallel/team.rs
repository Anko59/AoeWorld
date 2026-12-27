//! A shared set of sleeping helpers. A reservation is for a whole batch,
//! including any jobs that have yet to start. Nested and concurrent calls
//! take only unreserved helpers, so no worker waits for a slot held by its
//! parent. The caller always does a share itself.
use super::dispatch;
use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, Location, catch_unwind, resume_unwind},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use yastl::{Pool, ThreadConfig};

// A live server has one group. If a later replay is configured with more
// workers, add just the difference. Keep the high-water mark process-wide.
static TEAM: Mutex<Vec<Group>> = Mutex::new(Vec::new());

struct Group {
    pool: Pool,
    size: usize,
    reserved: usize,
}

struct Share {
    pool: Pool,
    index: usize,
    count: usize,
}

thread_local! {
    // A helper is outside the requesting Rayon registry, which might be a
    // narrower private pool. Carry its width across nested joins.
    static WIDTH: Cell<usize> = const { Cell::new(0) };
    static SLOT: usize = {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed)
    };
}

pub(super) fn slot() -> usize {
    SLOT.with(|&slot| slot)
}

pub(super) fn width() -> usize {
    match WIDTH.get() {
        0 => rayon::current_num_threads(),
        n => n,
    }
}

pub(super) struct Helpers {
    shares: Vec<Share>,
    width: usize,
    pub(super) count: usize,
}

impl Drop for Helpers {
    fn drop(&mut self) {
        let mut team = TEAM.lock().unwrap_or_else(|e| e.into_inner());
        for share in &self.shares {
            team[share.index].reserved -= share.count;
        }
    }
}

impl Helpers {
    pub(super) fn take(
        site: &'static Location<'static>,
        items: usize,
        grain: usize,
    ) -> Option<Self> {
        let wanted = (items / grain).saturating_sub(1);
        let helpers = if wanted == 0 {
            None
        } else {
            Self::reserve(wanted)
        };
        dispatch::record(site, items, helpers.as_ref().map_or(0, |h| h.count));
        helpers
    }

    pub(super) fn split(
        site: &'static Location<'static>,
        items: usize,
        fork: bool,
    ) -> Option<Self> {
        let helpers = if fork { Self::reserve(1) } else { None };
        dispatch::record(site, items, usize::from(helpers.is_some()));
        helpers
    }

    fn reserve(wanted: usize) -> Option<Self> {
        let width = width();
        if width == 1 {
            return None;
        }
        let mut team = TEAM.lock().unwrap_or_else(|e| e.into_inner());
        let size: usize = team.iter().map(|g| g.size).sum();
        if size < width - 1 {
            let extra = width - 1 - size;
            let config = ThreadConfig::new().prefix("tick");
            let pool = Pool::with_config(extra, config);
            team.push(Group {
                pool,
                size: extra,
                reserved: 0,
            });
        }
        let busy: usize = team.iter().map(|g| g.reserved).sum();
        let count = wanted.min((width - 1).saturating_sub(busy));
        if count == 0 {
            return None;
        }
        let mut shares = Vec::with_capacity(team.len());
        let mut needed = count;
        for (index, group) in team.iter_mut().enumerate() {
            let n = needed.min(group.size - group.reserved);
            if n > 0 {
                shares.push(Share {
                    pool: group.pool.clone(),
                    index,
                    count: n,
                });
                group.reserved += n;
                needed -= n;
                if needed == 0 {
                    break;
                }
            }
        }
        Some(Self {
            shares,
            width,
            count,
        })
    }

    /// Give each helper its own nonempty part. Keep panics out of the
    /// persistent workers, join all borrowed work, then unwind on the caller.
    pub(super) fn run<T: Send, R>(
        &self,
        seeds: &mut [T],
        helper: impl Fn(&mut T) + Sync,
        caller: impl FnOnce() -> R,
    ) -> R {
        debug_assert_eq!(seeds.len(), self.count);
        let failure = Mutex::new(None);
        let result = submit(
            &self.shares,
            seeds,
            &|seed| {
                WIDTH.set(self.width);
                let result = catch_unwind(AssertUnwindSafe(|| helper(seed)));
                WIDTH.set(0);
                if let Err(payload) = result {
                    *failure.lock().unwrap_or_else(|e| e.into_inner()) = Some(payload);
                }
            },
            caller,
        );
        if let Some(payload) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
            resume_unwind(payload);
        }
        result
    }
}

fn submit<T: Send, R>(
    shares: &[Share],
    seeds: &mut [T],
    helper: &(impl Fn(&mut T) + Sync),
    caller: impl FnOnce() -> R,
) -> R {
    let Some((group, rest)) = shares.split_first() else {
        return caller();
    };
    let (here, tail) = seeds.split_at_mut(group.count);
    group.pool.scoped(|scope| {
        for seed in here {
            scope.execute(move || helper(seed));
        }
        submit(rest, tail, helper, caller)
    })
}

/// A speculative decision has its own synchronous fallback at the deadline.
/// Do not queue stale work behind an occupied team.
#[track_caller]
pub(super) fn speculate(work: impl FnOnce() + Send + 'static) {
    let Some(helper) = Helpers::reserve(1) else {
        return;
    };
    dispatch::record(Location::caller(), 1, 1);
    let pool = helper.shares[0].pool.clone();
    pool.spawn(move || {
        WIDTH.set(helper.width);
        let _ = catch_unwind(AssertUnwindSafe(work));
        WIDTH.set(0);
        drop(helper);
    });
}
