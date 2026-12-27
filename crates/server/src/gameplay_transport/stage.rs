//! Drive the real writer alongside a scripted tick, without a listener or
//! a socket. Only the stage census uses this. The sink is always ready, so
//! we measure the writer and its queue, not congestion or system calls.
use super::{GameplayServerMessage, Message, Sink, write_messages};
use crate::{gameplay::probe::handoff, gameplay_match::Delivered};
use std::{
    future::poll_fn,
    hash::{DefaultHasher, Hash, Hasher},
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, Wake, Waker},
    time::Instant,
};
use tokio::sync::{OwnedMutexGuard, mpsc, oneshot};

/// Follow the same validation, repair and rejection rules as the writer.
pub(crate) fn encode(message: GameplayServerMessage) -> Result<Vec<u8>, String> {
    super::degrade::encode(message).map_err(|error| error.to_string())
}

impl crate::HeadlessMatch {
    /// Process totals since startup. A comparison runs one game per process.
    pub fn wire_violations(&self) -> std::collections::BTreeMap<String, u64> {
        super::degrade::SEEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(&(message, rule), &count)| (format!("{message}/{rule}"), count))
            .collect()
    }
}

struct Forward {
    task: Waker,
    wakes: Arc<AtomicUsize>,
}

impl Wake for Forward {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.wakes.fetch_add(1, Ordering::Relaxed);
        self.task.wake_by_ref();
    }
}

#[derive(Default)]
struct Frames {
    sent: Delivered,
    digest: DefaultHasher,
}

impl Sink<Message> for Frames {
    type Error = ();

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        Poll::Ready(Ok(()))
    }

    fn start_send(mut self: Pin<&mut Self>, frame: Message) -> Result<(), ()> {
        let Message::Binary(bytes) = frame else {
            return Err(());
        };
        self.sent.messages += 1;
        self.sent.bytes += bytes.len() as u64;
        bytes.as_ref().hash(&mut self.digest);
        Ok(())
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        Poll::Ready(Ok(()))
    }
}

/// Start with an empty queue, after the welcome. The two control signals
/// use the original waker. Count only wake requests from the writer future.
pub(crate) async fn receive(
    mut receiver: OwnedMutexGuard<mpsc::Receiver<GameplayServerMessage>>,
    ready: oneshot::Sender<()>,
    mut finished: oneshot::Receiver<()>,
) -> Result<(Delivered, u64), String> {
    if !receiver.is_empty() {
        return Err("drain the scripted welcome and previous frames first".into());
    }
    let wakes = Arc::new(AtomicUsize::new(0));
    let mut sink = Frames::default();
    let mut ready = Some(ready);
    {
        // A single bounded tick, with no pending sink operations. Disable
        // cooperative yields only here so Pending always means an empty
        // queue. Poll once after observing completion to drain the tail.
        let writer = tokio::task::unconstrained(write_messages(&mut sink, &mut receiver));
        tokio::pin!(writer);
        poll_fn(|cx| {
            let done = Pin::new(&mut finished).poll(cx).is_ready();
            let forward = Waker::from(Arc::new(Forward {
                task: cx.waker().clone(),
                wakes: wakes.clone(),
            }));
            let start = Instant::now();
            let state = writer.as_mut().poll(&mut Context::from_waker(&forward));
            handoff::work("writer_poll", start);
            if let Poll::Ready(result) = state {
                return Poll::Ready(Err(match result {
                    Ok(()) => "scripted writer closed during a tick".to_owned(),
                    Err(error) => error.to_string(),
                }));
            }
            if let Some(ready) = ready.take() {
                let _ = ready.send(());
            }
            if done {
                Poll::Ready(Ok(()))
            } else {
                Poll::Pending
            }
        })
        .await?;
    }
    handoff::count("writer_wakes", wakes.load(Ordering::Relaxed));
    Ok((sink.sent, sink.digest.finish()))
}
