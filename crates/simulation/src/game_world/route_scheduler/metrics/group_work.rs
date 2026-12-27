//! What marching groups cost, counted by parallel readers.
use super::RouteMetrics;

/// Shared by parallel movement readers and their polylines. Never hashed or
/// consulted by movement decisions. Each worker adds to its own cache line:
/// a single shared counter took about 300,000 contended writes a tick and made
/// the parallel proposals take turns on it. Addition is independent of order.
#[derive(Debug, Default)]
pub(crate) struct GroupWork {
    shards: [GroupWorkShard; 16],
}

#[derive(Debug, Default)]
#[repr(align(64))]
struct GroupWorkShard {
    members: std::sync::atomic::AtomicU64,
    path: std::sync::atomic::AtomicU64,
    path_writes: std::sync::atomic::AtomicU64,
    collision: std::sync::atomic::AtomicU64,
    overflow: std::sync::atomic::AtomicU64,
}

impl GroupWork {
    fn shard(&self) -> &GroupWorkShard {
        &self.shards[crate::game_world::parallel::worker_slot() % self.shards.len()]
    }
    pub(crate) fn members(&self, count: u64) {
        self.shard()
            .members
            .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn path(&self, count: u64) {
        self.shard()
            .path
            .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
    }
    /// Members given open ground near the goal, their own place being unusable.
    pub(crate) fn overflow(&self, count: u64) {
        self.shard()
            .overflow
            .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn overflowed(&self) -> u64 {
        let load = |s: &GroupWorkShard| s.overflow.load(std::sync::atomic::Ordering::Relaxed);
        self.shards.iter().map(load).sum()
    }
    pub(crate) fn path_write(&self) {
        self.shard()
            .path_writes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn collision(&self, count: u64) {
        if self.collision_enabled() {
            self.shard()
                .collision
                .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
        }
    }
    pub(crate) fn snapshot(&self, metrics: &mut RouteMetrics) {
        use std::sync::atomic::Ordering::Relaxed;
        let total = |field: fn(&GroupWorkShard) -> &std::sync::atomic::AtomicU64| {
            self.shards.iter().map(|s| field(s).load(Relaxed)).sum()
        };
        metrics.group_member_work = total(|s| &s.members);
        metrics.group_path_work = total(|s| &s.path);
        metrics.group_path_writes = total(|s| &s.path_writes);
        metrics.group_collision_work = total(|s| &s.collision);
    }
}

#[cfg(not(test))]
impl GroupWork {
    #[inline(always)]
    fn collision_enabled(&self) -> bool {
        true
    }
}

#[cfg(test)]
thread_local! {
    static ORACLE_COLLISIONS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
impl GroupWork {
    fn collision_enabled(&self) -> bool {
        !ORACLE_COLLISIONS.get()
    }

    /// Reference validation is not engine work; nested scopes and unwinding
    /// restore accounting before the next mover on this worker.
    pub(crate) fn unmeasured<R>(f: impl FnOnce() -> R) -> R {
        ORACLE_COLLISIONS.with(|flag| {
            struct Restore<'a>(&'a std::cell::Cell<bool>, bool);
            impl Drop for Restore<'_> {
                fn drop(&mut self) {
                    self.0.set(self.1);
                }
            }
            let _restore = Restore(flag, flag.replace(true));
            f()
        })
    }
}
