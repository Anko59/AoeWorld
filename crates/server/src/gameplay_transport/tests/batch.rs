//! The writer of one gameplay socket: which frames reach the peer, in which
//! order, and in how many flushes. A tick queues several small frames for a
//! client, and every flush is a write to its socket.
use super::super::{SEND_TIMEOUT, SendFailure, write_messages};
use aoe_core::Tick;
use aoe_protocol::{CommandResult, GameplayServerMessage, decode_gameplay_server};
use axum::extract::ws::Message;
use futures_util::Sink;
use std::{
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Wake, Waker},
    time::Duration,
};
use tokio::{
    sync::mpsc::{self},
    time::{Instant, timeout},
};

/// The capacity `handle_socket` gives a session's queue.
const SESSION_QUEUE: usize = 64;

#[derive(Default)]
struct Record {
    frames: Vec<GameplayServerMessage>,
    /// `F` for a frame and `|` for a completed flush, in order: "FF|F|" is two
    /// frames in one flush, then a third in its own.
    shape: String,
}

/// How a socket stops cooperating.
#[derive(Clone, Copy)]
enum Trouble {
    /// Takes this many frames, then is never ready for another.
    FullAfter(usize),
    /// Takes this many frames, then refuses the next.
    BrokenAfter(usize),
    /// Takes frames and never finishes flushing them.
    NeverFlushes,
    /// Takes frames and fails to flush them.
    FailsToFlush,
}

/// The socket end of a session. Clones share one record, so a test keeps one
/// while the writer borrows the other.
#[derive(Clone, Default)]
struct Socket {
    record: Arc<Mutex<Record>>,
    trouble: Option<Trouble>,
}

impl Socket {
    fn with(trouble: Trouble) -> Self {
        Self {
            trouble: Some(trouble),
            ..Self::default()
        }
    }

    fn frames(&self) -> Vec<GameplayServerMessage> {
        self.record.lock().unwrap().frames.clone()
    }

    fn shape(&self) -> String {
        self.record.lock().unwrap().shape.clone()
    }

    fn taken(&self) -> usize {
        self.record.lock().unwrap().frames.len()
    }
}

impl Sink<Message> for Socket {
    type Error = ();

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        match self.trouble {
            Some(Trouble::FullAfter(limit)) if self.taken() >= limit => Poll::Pending,
            _ => Poll::Ready(Ok(())),
        }
    }

    fn start_send(self: Pin<&mut Self>, frame: Message) -> Result<(), ()> {
        if let Some(Trouble::BrokenAfter(limit)) = self.trouble
            && self.taken() >= limit
        {
            return Err(());
        }
        let Message::Binary(bytes) = frame else {
            panic!("the writer sends binary frames only: {frame:?}");
        };
        let message = decode_gameplay_server(&bytes).expect("a frame the client can decode");
        let mut record = self.record.lock().unwrap();
        record.frames.push(message);
        record.shape.push('F');
        Ok(())
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        match self.trouble {
            Some(Trouble::NeverFlushes) => Poll::Pending,
            Some(Trouble::FailsToFlush) => Poll::Ready(Err(())),
            _ => {
                self.record.lock().unwrap().shape.push('|');
                Poll::Ready(Ok(()))
            }
        }
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
        Poll::Ready(Ok(()))
    }
}

fn ack(sequence: u64) -> GameplayServerMessage {
    GameplayServerMessage::CommandAck {
        sequence,
        result: CommandResult::Accepted,
        applied_tick: Tick(sequence),
    }
}

type Queue = (
    mpsc::Sender<GameplayServerMessage>,
    mpsc::Receiver<GameplayServerMessage>,
);

/// A session's queue that already holds `messages`.
fn queue(messages: impl IntoIterator<Item = GameplayServerMessage>) -> Queue {
    let (sender, receiver) = mpsc::channel(SESSION_QUEUE);
    for message in messages {
        sender.try_send(message).expect("room in the queue");
    }
    (sender, receiver)
}

/// How many queued frames the writer has not taken.
fn waiting(sender: &mpsc::Sender<GameplayServerMessage>) -> usize {
    sender.max_capacity() - sender.capacity()
}

/// Set when the writer asks to run again without waiting for anything.
#[derive(Default)]
struct WokeItself(AtomicBool);

impl Wake for WokeItself {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Runs `writer` until it waits for something from outside (a frame, the
/// socket, the clock), as its task does between two wake-ups. One poll is
/// not enough for a writer that yields to the scheduler on its way.
async fn settle<F: Future + Unpin>(writer: &mut F) -> Poll<F::Output> {
    for _ in 0..SESSION_QUEUE {
        let woke_itself = Arc::new(WokeItself::default());
        let waker = Waker::from(woke_itself.clone());
        let polled = Pin::new(&mut *writer).poll(&mut Context::from_waker(&waker));
        // The scheduler delivers a yield's wake-up once this task yields too.
        tokio::task::yield_now().await;
        if polled.is_ready() || !woke_itself.0.load(Ordering::Relaxed) {
            return polled;
        }
    }
    panic!("the writer keeps waking itself instead of waiting");
}

#[tokio::test]
async fn frames_queued_while_the_writer_waits_are_one_more_flush() {
    let (sender, mut receiver) = queue((1..=3).map(ack));
    let socket = Socket::default();
    let mut wire = socket.clone();
    let mut writer = std::pin::pin!(write_messages(&mut wire, &mut receiver));
    assert!(settle(&mut writer).await.is_pending());
    assert_eq!(socket.shape(), "FFF|", "three frames queued together");
    for sequence in 4..=7 {
        sender.try_send(ack(sequence)).unwrap();
    }
    assert!(settle(&mut writer).await.is_pending());
    assert_eq!(socket.frames(), (1..=7).map(ack).collect::<Vec<_>>());
    assert_eq!(
        socket.shape(),
        "FFF|FFFF|",
        "one flush per wake-up, however many frames were waiting"
    );
}

#[tokio::test]
async fn a_lone_frame_is_flushed_before_the_writer_waits_again() {
    let (sender, mut receiver) = queue([]);
    let socket = Socket::default();
    let mut wire = socket.clone();
    let mut writer = std::pin::pin!(write_messages(&mut wire, &mut receiver));
    assert!(settle(&mut writer).await.is_pending());
    assert_eq!(socket.shape(), "", "an idle writer leaves the socket alone");
    for (sequence, shape) in [(1, "F|"), (2, "F|F|")] {
        sender.try_send(ack(sequence)).unwrap();
        assert!(settle(&mut writer).await.is_pending());
        assert_eq!(socket.shape(), shape, "no frame waits for the next one");
    }
}

#[tokio::test]
async fn frames_the_socket_cannot_take_stay_in_the_bounded_queue() {
    let (sender, mut receiver) = queue((1..=10).map(ack));
    let socket = Socket::with(Trouble::FullAfter(3));
    let mut wire = socket.clone();
    let mut writer = std::pin::pin!(write_messages(&mut wire, &mut receiver));
    assert!(settle(&mut writer).await.is_pending());
    assert_eq!(socket.frames(), (1..=3).map(ack).collect::<Vec<_>>());
    assert_eq!(
        waiting(&sender),
        6,
        "the writer holds the one frame the socket was not ready for"
    );
}

#[tokio::test]
async fn a_socket_that_refuses_a_frame_or_a_flush_ends_the_writer_with_a_write_failure() {
    let (_sender, mut receiver) = queue((1..=4).map(ack));
    let socket = Socket::with(Trouble::BrokenAfter(2));
    let outcome = write_messages(&mut socket.clone(), &mut receiver).await;
    assert!(matches!(outcome, Err(SendFailure::Write)), "{outcome:?}");
    assert_eq!(socket.frames(), [ack(1), ack(2)]);
    assert_eq!(
        receiver.try_recv().ok(),
        Some(ack(4)),
        "the refused frame was taken, the next was not"
    );

    let (_sender, mut receiver) = queue([ack(1)]);
    let mut socket = Socket::with(Trouble::FailsToFlush);
    let outcome = write_messages(&mut socket, &mut receiver).await;
    assert!(matches!(outcome, Err(SendFailure::Write)), "{outcome:?}");
}

/// Advance the socket and its watchdog on the same paused Tokio clock.
#[tokio::test(start_paused = true)]
async fn a_stalled_socket_ends_the_writer_at_the_send_timeout_and_an_idle_queue_does_not() {
    let stalled = |trouble: Trouble| async move {
        let (_sender, mut receiver) = queue((1..=3).map(ack));
        let mut socket = Socket::with(trouble);
        let started = Instant::now();
        // A writer that never gives up fails here instead of hanging the suite.
        let writer = write_messages(&mut socket, &mut receiver);
        let outcome = timeout(SEND_TIMEOUT * 2, writer).await;
        (outcome, started.elapsed())
    };
    let idle = async {
        let (_sender, mut receiver) = queue([]);
        let mut socket = Socket::default();
        let writer = write_messages(&mut socket, &mut receiver);
        timeout(SEND_TIMEOUT + Duration::from_millis(500), writer).await
    };
    let (unready, unready_later, unflushed, idle) = tokio::join!(
        stalled(Trouble::FullAfter(0)),
        stalled(Trouble::FullAfter(2)),
        stalled(Trouble::NeverFlushes),
        idle,
    );
    for (outcome, waited) in [unready, unready_later, unflushed] {
        assert!(
            matches!(outcome, Ok(Err(SendFailure::Timeout))),
            "{outcome:?}"
        );
        assert!(waited >= SEND_TIMEOUT, "gave up after {waited:?}");
    }
    assert!(
        idle.is_err(),
        "waiting for the next frame is not a slow write: {idle:?}"
    );
}
