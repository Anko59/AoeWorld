//! Untimed stage census of the boundaries between async and blocking work.
//! Shared by the headless driver and the live server's delivery paths.
use std::{collections::BTreeMap, sync::Mutex, time::Instant};

#[derive(Default, serde::Serialize)]
struct Boundary {
    calls: u64,
    empty: u64,
    items: u64,
    queue_ns: u64,
    work_ns: u64,
    resume_ns: u64,
}

static TOTALS: Mutex<BTreeMap<&'static str, Boundary>> = Mutex::new(BTreeMap::new());

fn add(name: &'static str, items: usize, times: Option<[Instant; 4]>) {
    let mut totals = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
    let row = totals.entry(name).or_default();
    row.calls += 1;
    row.items += items as u64;
    row.empty += u64::from(items == 0);
    if let Some([submitted, started, done, resumed]) = times {
        row.queue_ns += (started - submitted).as_nanos() as u64;
        row.work_ns += (done - started).as_nanos() as u64;
        row.resume_ns += (resumed - done).as_nanos() as u64;
    }
}

pub(crate) fn count(name: &'static str, items: usize) {
    if aoe_simulation::parallel_dispatch::enabled() {
        add(name, items, None);
    }
}

pub(crate) fn work(name: &'static str, start: Instant) {
    if aoe_simulation::parallel_dispatch::enabled() {
        let end = Instant::now();
        add(name, 1, Some([start, start, end, end]));
    }
}

/// Time until a lock is granted. Count the wait separately from the work
/// done with the guard, which is already included in the tick phases.
pub(crate) async fn acquire<T>(name: &'static str, lock: impl Future<Output = T>) -> T {
    if !aoe_simulation::parallel_dispatch::enabled() {
        return lock.await;
    }
    let start = Instant::now();
    let guard = lock.await;
    let end = Instant::now();
    add(name, 1, Some([start, end, end, end]));
    guard
}

pub(crate) async fn blocking<T: Send + 'static>(
    name: &'static str,
    items: usize,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    if !aoe_simulation::parallel_dispatch::enabled() {
        return tokio::task::spawn_blocking(work).await;
    }
    let submitted = Instant::now();
    let (out, started, done) = tokio::task::spawn_blocking(move || {
        let started = Instant::now();
        (work(), started, Instant::now())
    })
    .await?;
    add(
        name,
        items,
        Some([submitted, started, done, Instant::now()]),
    );
    Ok(out)
}

impl super::GameplayService {
    /// Drain the process-wide boundaries counted during a dispatch census.
    pub fn take_worker_handoffs(&self) -> impl serde::Serialize + use<> {
        std::mem::take(&mut *TOTALS.lock().unwrap_or_else(|e| e.into_inner()))
    }
}
