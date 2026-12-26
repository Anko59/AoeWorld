//! Kingdom statistics are copied out at simulation boundaries. The writer
//! owns serialization, compaction and I/O, independently of the tick lock.
use aoe_core::{PlayerId, REFERENCE_HZ};
use aoe_simulation::{GameWorld, MatchStatistics, MinuteStatistics, StatisticsCheckpoint};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
};
use tempfile::TempDir;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot, watch};

mod admin;
mod archive;
mod index;
mod routes;
mod seal;
#[cfg(test)]
mod tests;
mod whole;
mod window;

pub(super) fn routes() -> axum::Router<crate::AppState> {
    routes::routes().merge(admin::routes())
}

const STEP: u64 = 5 * REFERENCE_HZ as u64;
const MINUTE: u64 = 60 * REFERENCE_HZ as u64;
const QUEUE: usize = 8;
const RECENT: usize = 16;
const NO_SAMPLE: u64 = u64::MAX;

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Prefix {
    id: String,
    through: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct SavedHistory {
    counters: StatisticsCheckpoint,
    segments: Vec<Prefix>,
}

struct Imported {
    folder: Arc<TempDir>,
    segments: Vec<Prefix>,
}

impl SavedHistory {
    pub(crate) fn pin(&self, directory: &Path) -> io::Result<Option<Arc<TempDir>>> {
        let Some(parent) = directory.parent().filter(|_| directory.is_dir()) else {
            return Ok(None);
        };
        let make = || {
            tempfile::Builder::new()
                .prefix(".loaded-history-")
                .tempdir_in(parent)
        };
        let pinned = make().or_else(|_| tempfile::tempdir())?;
        copy_segments(directory, pinned.path(), &self.segments, false)?;
        Ok(Some(Arc::new(pinned)))
    }
}

fn copy_segments(source: &Path, target: &Path, segments: &[Prefix], sync: bool) -> io::Result<()> {
    for prefix in segments {
        if let Some(path) = seal::resolve(source, prefix).filter(|path| path.is_dir())
            && let Some(output) = seal::resolve(target, prefix)
        {
            seal::copy(&path, &output, sync)?;
        }
    }
    Ok(())
}

enum Job {
    Sample {
        sample: MatchStatistics,
        _pair_space: Option<OwnedSemaphorePermit>,
    },
    Minute(MinuteStatistics),
    /// One line of the minute telemetry.
    Machine {
        tick: u64,
        line: String,
    },
    Seal {
        folder: Arc<TempDir>,
        through: u64,
        complete: oneshot::Sender<io::Result<Option<Prefix>>>,
        admission: tokio::sync::OwnedMutexGuard<()>,
    },
}

struct Published {
    tail: VecDeque<Arc<MatchStatistics>>,
}

#[derive(Default)]
struct Pressure {
    queued: AtomicUsize,
    peak: AtomicUsize,
    dropped: AtomicU64,
    max_write_us: AtomicU64,
}

/// A minute that could not be written is missing from the record; the rest goes on.
fn count_failure(pressure: &Pressure, written: io::Result<()>) {
    if let Err(error) = written {
        tracing::warn!(%error, "a minute of the match was not recorded");
        pressure.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

struct Journal {
    root: Arc<TempDir>,
    imported: Option<Imported>,
    sender: mpsc::SyncSender<Job>,
    committed: watch::Receiver<Option<u64>>,
    recent: Arc<Mutex<Published>>,
    pressure: Arc<Pressure>,
    pair_space: Arc<Semaphore>,
    seals: Arc<tokio::sync::Mutex<()>>,
}

pub(crate) struct History {
    journal: Option<Journal>,
    sampled: AtomicU64,
    submitted: AtomicU64,
    finished: AtomicBool,
    max_sample_us: AtomicU64,
    max_minute_us: AtomicU64,
}

impl History {
    pub(crate) fn new(world: &mut GameWorld) -> Self {
        Self::with_prefix(world, None, None)
    }

    pub(crate) fn restored(
        world: &mut GameWorld,
        saved: SavedHistory,
        folder: Option<Arc<TempDir>>,
    ) -> Self {
        let imported = folder.map(|folder| {
            let segments = saved
                .segments
                .into_iter()
                .filter(|prefix| {
                    seal::resolve(folder.path(), prefix).is_some_and(|path| path.is_dir())
                })
                .collect();
            Imported { folder, segments }
        });
        Self::with_prefix(world, Some(saved.counters), imported)
    }

    fn with_prefix(
        world: &mut GameWorld,
        counters: Option<StatisticsCheckpoint>,
        imported: Option<Imported>,
    ) -> Self {
        let resumed = imported
            .as_ref()
            .is_some_and(|imported| !imported.segments.is_empty());
        let history = Self {
            journal: Journal::open(imported)
                .inspect_err(|error| {
                    tracing::warn!(%error, "kingdom statistics journal unavailable");
                })
                .ok(),
            sampled: AtomicU64::new(world.statistics_tick()),
            submitted: AtomicU64::new(NO_SAMPLE),
            finished: AtomicBool::new(false),
            max_sample_us: AtomicU64::new(0),
            max_minute_us: AtomicU64::new(0),
        };
        world.start_match_statistics(counters);
        if !resumed {
            history.publish_minute(world);
            let mut baseline = world.take_match_statistics();
            baseline.start = baseline.tick;
            baseline.pairs.clear();
            for row in &mut baseline.realms {
                row.deliveries = [0; 4];
                row.villager_deliveries = [0; 4];
                row.villager_ticks = 0;
            }
            history.publish(baseline, false);
        }
        history
    }

    pub(crate) fn observe(&self, world: &mut GameWorld, final_sample: bool) {
        if self.journal.is_none() || self.finished.load(Ordering::Relaxed) {
            return;
        }
        if final_sample {
            self.finished.store(true, Ordering::Relaxed);
        }
        let last = self.sampled.load(Ordering::Relaxed);
        let now = world.statistics_tick();
        if now > last && (final_sample || now / STEP > last / STEP) {
            // Before the sample: a save that holds the sample holds the minute too.
            if final_sample || now / MINUTE > last / MINUTE {
                self.publish_minute(world);
            }
            let started = std::time::Instant::now();
            self.publish(world.take_match_statistics(), final_sample);
            self.max_sample_us
                .fetch_max(started.elapsed().as_micros() as u64, Ordering::Relaxed);
        }
    }

    fn publish_minute(&self, world: &mut GameWorld) {
        let started = std::time::Instant::now();
        if let Some(minute) = world.take_minute_statistics() {
            self.send(Job::Minute(minute));
        }
        self.max_minute_us
            .fetch_max(started.elapsed().as_micros() as u64, Ordering::Relaxed);
    }

    /// Keeps one line of the minute telemetry with the match.
    pub(crate) fn machine(&self, tick: u64, line: String) {
        self.send(Job::Machine { tick, line });
    }

    fn send(&self, job: Job) {
        if let Some(journal) = &self.journal
            && journal.sender.try_send(job).is_err()
        {
            journal.pressure.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn publish(&self, sample: MatchStatistics, final_sample: bool) {
        let tick = sample.tick;
        self.sampled.store(tick, Ordering::Relaxed);
        let Some(journal) = &self.journal else {
            return;
        };
        let pressure = &journal.pressure;
        let depth = pressure.queued.fetch_add(1, Ordering::Relaxed) + 1;
        // The channel has one extra slot for the final observation, one for a
        // save barrier, two for minutes and one for the machine's line. A finalized match admits no further samples.
        let job = if final_sample {
            Some(Job::Sample {
                sample,
                _pair_space: None,
            })
        } else {
            u32::try_from(sample.pairs.len())
                .ok()
                .filter(|_| depth <= QUEUE)
                .and_then(|weight| {
                    journal
                        .pair_space
                        .clone()
                        .try_acquire_many_owned(weight)
                        .ok()
                })
                .map(|permit| Job::Sample {
                    sample,
                    _pair_space: Some(permit),
                })
        };
        if job.is_some_and(|job| journal.sender.try_send(job).is_ok()) {
            pressure.peak.fetch_max(depth, Ordering::Relaxed);
            self.submitted.store(tick, Ordering::Relaxed);
        } else {
            pressure.queued.fetch_sub(1, Ordering::Relaxed);
            pressure.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(crate) fn diagnostics(&self) -> serde_json::Value {
        let Some(journal) = &self.journal else {
            return serde_json::Value::Null;
        };
        let pressure = &journal.pressure;
        serde_json::json!({
            "committed_tick": *journal.committed.borrow(),
            "queued": pressure.queued.load(Ordering::Relaxed),
            "peak_queued": pressure.peak.load(Ordering::Relaxed),
            "dropped": pressure.dropped.load(Ordering::Relaxed),
            "max_sample_us": self.max_sample_us.load(Ordering::Relaxed),
            "max_minute_us": self.max_minute_us.load(Ordering::Relaxed),
            "max_write_us": pressure.max_write_us.load(Ordering::Relaxed),
        })
    }

    pub(crate) fn checkpoint(
        &self,
        world: &GameWorld,
    ) -> Option<(StatisticsCheckpoint, Option<u64>)> {
        let cursor = self.submitted.load(Ordering::Relaxed);
        Some((
            world.match_statistics_checkpoint()?,
            (cursor != NO_SAMPLE).then_some(cursor),
        ))
    }

    pub(crate) async fn seal(
        &self,
        checkpoint: Option<(StatisticsCheckpoint, Option<u64>)>,
        folder: Arc<TempDir>,
    ) -> io::Result<Option<SavedHistory>> {
        let Some((counters, through)) = checkpoint else {
            return Ok(None);
        };
        let mut segments = Vec::new();
        if let Some(journal) = &self.journal {
            if let Some(imported) = &journal.imported {
                segments.clone_from(&imported.segments);
                let prefixes = segments.clone();
                let source = imported.folder.clone();
                let target = folder.clone();
                tokio::task::spawn_blocking(move || {
                    copy_segments(source.path(), target.path(), &prefixes, true)
                })
                .await
                .map_err(io::Error::other)??;
            }
            if let Some(through) = through {
                let admission = journal.seals.clone().lock_owned().await;
                let (complete, result) = oneshot::channel();
                let sender = journal.sender.clone();
                tokio::task::spawn_blocking(move || {
                    sender.send(Job::Seal {
                        folder,
                        through,
                        complete,
                        admission,
                    })
                })
                .await
                .map_err(io::Error::other)?
                .map_err(|_| io::Error::other("kingdom history writer stopped"))?;
                segments.extend(result.await.map_err(io::Error::other)??);
            }
        }
        Ok(Some(SavedHistory { counters, segments }))
    }
}

impl Journal {
    fn open(imported: Option<Imported>) -> io::Result<Self> {
        let root = Arc::new(
            tempfile::Builder::new()
                .prefix("aoe-statistics-")
                .tempdir()?,
        );
        let recent = Arc::new(Mutex::new(Published {
            tail: VecDeque::with_capacity(RECENT),
        }));
        let pressure = Arc::new(Pressure::default());
        let worker_pressure = pressure.clone();
        let (sender, receiver) = mpsc::sync_channel(QUEUE + 5);
        let (committed_tx, committed) = watch::channel(None);
        let worker_root = root.clone();
        let worker_recent = recent.clone();
        std::thread::Builder::new().name("kingdom-statistics".to_owned()).spawn(move || {
            let mut writer = archive::Writer::new(worker_root.path());
            let mut failed = false;
            while let Ok(job) = receiver.recv() {
                match job {
                    Job::Sample { mut sample, _pair_space } => {
                        worker_pressure.queued.fetch_sub(1, Ordering::Relaxed);
                        if failed {
                            worker_pressure.dropped.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                        let started = std::time::Instant::now();
                        let tick = sample.tick;
                        if let Err(error) = writer.append(&sample) {
                            tracing::warn!(%error, "kingdom statistics writer stopped recording");
                            failed = true;
                            worker_pressure.dropped.fetch_add(1, Ordering::Relaxed);
                        } else {
                            // Pair data has its own disk index. Only gauge rows
                            // and flows are needed in the bounded hot tail.
                            sample.pairs = Vec::new();
                            let mut published = worker_recent.lock().unwrap_or_else(|e| e.into_inner());
                            if published.tail.len() == published.tail.capacity() {
                                published.tail.pop_front();
                            }
                            published.tail.push_back(Arc::new(sample));
                            committed_tx.send_replace(Some(tick));
                        }
                        worker_pressure.max_write_us.fetch_max(started.elapsed().as_micros() as u64, Ordering::Relaxed);
                    }
                    Job::Minute(minute) => {
                        let written = writer.whole.minute(minute);
                        count_failure(&worker_pressure, written);
                    }
                    Job::Machine { tick, line } => {
                        let written = writer.whole.machine(tick, &line);
                        count_failure(&worker_pressure, written);
                    }
                    Job::Seal { folder, through, complete, admission } => {
                        let committed = *committed_tx.borrow();
                        let result = committed.map(|at| seal::prefix(worker_root.path(), folder.path(), at.min(through))).transpose();
                        let _ = complete.send(result);
                        drop(admission);
                    }
                }
            }
        })?;
        Ok(Self {
            root,
            imported,
            sender,
            committed,
            recent,
            pressure,
            pair_space: Arc::new(Semaphore::new(131_072)),
            seals: Arc::default(),
        })
    }

    fn segments(&self) -> Vec<(PathBuf, u64)> {
        let mut segments = Vec::new();
        if let Some(imported) = &self.imported {
            segments.extend(imported.segments.iter().filter_map(|p| {
                seal::resolve(imported.folder.path(), p).map(|path| (path, p.through))
            }));
        }
        if let Some(through) = *self.committed.borrow() {
            segments.push((self.root.path().to_owned(), through));
        }
        segments
    }
}

impl History {
    pub(crate) fn recent_bytes(&self) -> usize {
        use crate::gameplay::probe::memory::{deque, vector};
        let Some(journal) = &self.journal else {
            return 0;
        };
        let recent = journal.recent.lock().unwrap_or_else(|e| e.into_inner());
        deque(&recent.tail)
            + recent
                .tail
                .iter()
                .map(|sample| {
                    size_of::<MatchStatistics>() + vector(&sample.realms) + vector(&sample.pairs)
                })
                .sum::<usize>()
    }
}
