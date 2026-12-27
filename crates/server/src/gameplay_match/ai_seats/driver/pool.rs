//! One FIFO for the live seats, independent of the tick. Each seat can have
//! only one outstanding decision. Receiving from an empty channel parks the
//! worker; there are no other queues to search.
use std::{
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::OnceLock,
    thread,
};

type Job = Box<dyn FnOnce() + Send>;
pub(super) struct Pool(flume::Sender<Job>);

impl Pool {
    fn new(workers: usize) -> io::Result<Self> {
        let (send, receive) = flume::unbounded::<Job>();
        for index in 0..workers {
            let jobs = receive.clone();
            thread::Builder::new()
                .name(format!("aoe-ai-{index}"))
                .spawn(move || {
                    while let Ok(job) = jobs.recv() {
                        // A failed seat drops its reply. Keep the worker for the next seat.
                        if catch_unwind(AssertUnwindSafe(job)).is_err() {
                            tracing::error!("live Rust AI worker panicked");
                        }
                    }
                })?;
        }
        Ok(Self(send))
    }

    pub(super) fn spawn_fifo(&self, job: impl FnOnce() + Send + 'static) {
        // If every receiver is gone, dropping the job also closes its reply.
        let _ = self.0.send(Box::new(job));
    }
}

pub(super) fn pool() -> Result<&'static Pool, &'static io::Error> {
    static POOL: OnceLock<io::Result<Pool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let cores = thread::available_parallelism().map_or(1, usize::from);
        Pool::new((cores / 4).clamp(1, 8))
    })
    .as_ref()
}

#[cfg(test)]
mod tests;
