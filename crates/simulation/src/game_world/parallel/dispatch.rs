//! Optional batch census for the native stage runner. Kept apart from the
//! single-thread instruction meter, which changes how a batch is scheduled.
use std::{
    collections::BTreeMap,
    panic::Location,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

static ENABLED: AtomicBool = AtomicBool::new(false);
static SITES: Mutex<BTreeMap<String, Site>> = Mutex::new(BTreeMap::new());

#[derive(Default, serde::Serialize)]
pub struct Site {
    pub calls: u64,
    pub items: u64,
    pub empty: u64,
    pub singleton: u64,
    pub inline: u64,
    /// Helper jobs submitted, excluding the caller. A helper may receive a
    /// second batch without a kernel sleep in between.
    pub helpers: u64,
    pub widest: usize,
    pub shared_items: u64,
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn start() {
    ENABLED.store(true, Ordering::Release);
}

pub fn finish() -> BTreeMap<String, Site> {
    ENABLED.store(false, Ordering::Release);
    std::mem::take(&mut *SITES.lock().unwrap_or_else(|e| e.into_inner()))
}

#[inline]
pub(super) fn record(site: &'static Location<'static>, items: usize, helpers: usize) {
    if enabled() {
        add(site, items, helpers);
    }
}

#[cold]
fn add(site: &'static Location<'static>, items: usize, helpers: usize) {
    let mut sites = SITES.lock().unwrap_or_else(|e| e.into_inner());
    let row = sites
        .entry(format!("{}:{}", site.file(), site.line()))
        .or_default();
    row.calls += 1;
    row.items += items as u64;
    row.empty += u64::from(items == 0);
    row.singleton += u64::from(items == 1);
    row.inline += u64::from(helpers == 0);
    row.helpers += helpers as u64;
    row.widest = row.widest.max(helpers);
    if helpers != 0 {
        row.shared_items += items as u64;
    }
}
