//! Two bounded lanes sharing the same off-tick workers. A worker chooses the
//! human camera lane when it becomes available, rather than reserving a FIFO
//! worker position for every speculative request ahead of the camera.
use super::*;
use std::collections::VecDeque;
use tokio::sync::{OwnedSemaphorePermit, oneshot};

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub(super) struct Jobs {
    camera: VecDeque<Job>,
    background: VecDeque<Job>,
    /// Includes a worker waiting for admission or about to start.
    draining: usize,
    #[cfg(test)]
    pub(super) starts: usize,
}

impl Jobs {
    fn start(jobs: Arc<Mutex<Self>>, permit: OwnedSemaphorePermit) {
        // Another worker may have finished the whole burst by now.
        let Some(first) = Self::next(&jobs) else {
            return;
        };
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let mut next = Some(first);
            let mut done = 0;
            while let Some(job) = next {
                // A failed job closes just its own reply channel.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
                    tracing::warn!("terrain preparation worker failed");
                }
                done += 1;
                next = Self::next(&jobs);
            }
            crate::gameplay::probe::handoff::count("terrain_drain", done);
        });
    }

    /// Retire under the same lock as enqueue. A new job either has a
    /// drainer or will start one, even if it races the last pop.
    fn next(jobs: &Mutex<Self>) -> Option<Job> {
        let mut jobs = jobs.lock().unwrap_or_else(|e| e.into_inner());
        let job = jobs
            .camera
            .pop_front()
            .or_else(|| jobs.background.pop_front());
        if job.is_none() {
            jobs.draining -= 1;
        }
        job
    }
}

impl Preparation {
    pub(super) fn submit<T: Send + 'static>(
        &self,
        human: bool,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<oneshot::Receiver<T>, ()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(());
        }
        // Background/AI work cannot consume the camera's admission reserve.
        let slots = if human {
            &self.viewport_slots
        } else {
            &self.slots
        };
        let slot: OwnedSemaphorePermit = slots.clone().try_acquire_owned().map_err(|_| ())?;
        self.enqueue(human, slot, work)
    }

    /// Background work that waits for a free admission slot instead of being
    /// refused: the semaphore serves waiters in arrival order, so the wait is
    /// bounded by the jobs ahead. For callers that cannot drop or retry (the
    /// AI seats' chunks): the answer then never depends on how busy the
    /// lanes are.
    pub(super) async fn submit_queued<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<oneshot::Receiver<T>, ()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(());
        }
        let slot = self.slots.clone().acquire_owned().await.map_err(|_| ())?;
        self.enqueue(false, slot, work)
    }

    fn enqueue<T: Send + 'static>(
        &self,
        human: bool,
        slot: OwnedSemaphorePermit,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<oneshot::Receiver<T>, ()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(());
        }
        let (tx, rx) = oneshot::channel();
        let cancelled = self.cancelled.clone();
        let queued = std::time::Instant::now();
        let job: Job = Box::new(move || {
            let _slot = slot;
            if !cancelled.load(Ordering::Acquire) {
                let started = std::time::Instant::now();
                let _ = tx.send(work());
                if started.elapsed() > std::time::Duration::from_millis(200) {
                    tracing::info!(
                        human_viewport = human,
                        queue_us = started.duration_since(queued).as_micros() as u64,
                        work_us = started.elapsed().as_micros() as u64,
                        "terrain preparation timing"
                    );
                }
            }
        });
        let mut jobs = self.jobs.lock().map_err(|_| ())?;
        if self.cancelled.load(Ordering::Acquire) {
            return Err(());
        }
        if human {
            jobs.camera.push_back(job);
        } else {
            jobs.background.push_back(job);
        }
        // The worker semaphore is the only concurrency limit. An existing
        // worker will see this job before retiring. With none left, start
        // one waiter even if the last permit has not yet been returned.
        let workers = self.workers.clone();
        let admission = workers.clone().try_acquire_owned();
        if admission.is_err() && jobs.draining != 0 {
            return Ok(rx);
        }
        jobs.draining += 1;
        #[cfg(test)]
        {
            jobs.starts += 1;
        }
        drop(jobs);
        let jobs = self.jobs.clone();
        if let Ok(permit) = admission {
            Jobs::start(jobs, permit);
        } else {
            // The previous worker may have retired under the queue lock
            // and still be returning its permit. Never wait on the caller.
            tokio::spawn(async move {
                match workers.acquire_owned().await {
                    Ok(permit) => Jobs::start(jobs, permit),
                    Err(_) => {
                        // Retirement discards the queued replies.
                        jobs.lock().unwrap_or_else(|e| e.into_inner()).draining -= 1;
                    }
                }
            });
        }
        Ok(rx)
    }

    /// Release queued replies even if both workers are inside slow jobs.
    pub(super) fn cancel_queued(&self) {
        let mut queue = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        let pending = (
            std::mem::take(&mut queue.camera),
            std::mem::take(&mut queue.background),
        );
        drop(queue);
        drop(pending);
    }

    pub(super) async fn terrain<T: Send + 'static>(
        &self,
        human: bool,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, ()> {
        self.submit(human, work)?.await.map_err(|_| ())
    }

    pub(super) async fn terrain_queued<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, ()> {
        self.submit_queued(work).await?.await.map_err(|_| ())
    }
}

impl super::super::GameplayService {
    pub(crate) async fn prepare_terrain<T: Send + 'static>(
        &self,
        human: bool,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, ()> {
        self.preparation.terrain(human, work).await
    }

    /// `prepare_terrain` for background work that waits its turn when the
    /// lanes are full, rather than being refused.
    pub(crate) async fn prepare_terrain_queued<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, ()> {
        self.preparation.terrain_queued(work).await
    }
}
