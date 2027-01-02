//! The process that plays. A mind that never ends its answer, or fills the memory, ends this
//! process and no other. See `workers.rs` for who starts it.
use crate::{BoxError, arena::Who};
use nix::{
    sys::resource::{Resource, getrlimit, setrlimit},
    time::{ClockId, clock_gettime},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs, io,
    io::Write,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

/// Processor time for one answer, so that a busy machine changes nothing. Answers take
/// microseconds.
pub(crate) const PATIENCE: Duration = Duration::from_secs(20);
/// What a game may add to the memory of its process. A whole run needs less than half of it.
const MEMORY: u64 = 640 << 20;

/// One game to play, as a line to the process.
#[derive(Serialize, Deserialize)]
pub(crate) struct Order<G> {
    pub game: G,
    /// These minds have lost it before it begins.
    pub out: Vec<Who>,
    /// Name each mind before it is asked: the last name is known even when the process dies.
    pub mark: bool,
}

struct State {
    questions: u64,
    asked: Option<Who>,
    out: Vec<Who>,
    mark: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    questions: 0,
    asked: None,
    out: Vec::new(),
    mark: false,
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn is_out(who: Who) -> bool {
    state().out.contains(&who)
}

/// Lasts while a mind thinks.
pub(crate) struct Question;

impl Question {
    pub fn to(who: Who) -> Self {
        let mut state = state();
        state.questions += 1;
        state.asked = Some(who);
        if state.mark {
            say("ask", &who);
        }
        Self
    }
}

impl Drop for Question {
    fn drop(&mut self) {
        let mut state = state();
        state.asked = None;
        if state.mark {
            say("done", &());
        }
    }
}

fn say(word: &str, what: &impl Serialize) {
    let mut out = io::stdout().lock();
    let line = serde_json::to_string(what).map_err(io::Error::from);
    if line
        .and_then(|line| writeln!(out, "{word} {line}"))
        .and_then(|()| out.flush())
        .is_err()
    {
        // Nobody listens any more.
        std::process::exit(1);
    }
}

fn worked() -> Duration {
    clock_gettime(ClockId::CLOCK_PROCESS_CPUTIME_ID).map_or(Duration::ZERO, Duration::from)
}

/// End the process once one answer has taken `patience`.
fn guard(patience: Duration) {
    let (mut question, mut since) = (0, worked());
    loop {
        thread::sleep(patience / 20);
        let (number, asked) = {
            let state = state();
            (state.questions, state.asked)
        };
        match asked {
            Some(who) if number == question => {
                if worked().saturating_sub(since) > patience {
                    say("stuck", &who);
                    std::process::exit(0);
                }
            }
            _ => (question, since) = (number, worked()),
        }
    }
}

/// Without a limit one mind could fill the machine, and the others would pay for it.
fn limit_memory() -> Result<(), BoxError> {
    let status = fs::read_to_string("/proc/self/status")?;
    let used = status
        .lines()
        .find_map(|line| line.strip_prefix("VmData:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
        .ok_or("no VmData")?;
    let (_, most) = getrlimit(Resource::RLIMIT_DATA)?;
    setrlimit(Resource::RLIMIT_DATA, most.min(used * 1024 + MEMORY), most)?;
    setrlimit(Resource::RLIMIT_CORE, 0, 0)?;
    Ok(())
}

/// Play what comes in on the standard input, a line each, until it closes.
pub(crate) fn serve<G: DeserializeOwned, R: Serialize>(
    patience: Duration,
    play: impl Fn(G) -> Result<R, String>,
) -> Result<(), BoxError> {
    thread::spawn(move || guard(patience));
    limit_memory()?;
    for line in io::stdin().lines() {
        let order: Order<G> = serde_json::from_str(&line?)?;
        {
            let mut state = state();
            (state.out, state.mark) = (order.out, order.mark);
        }
        match play(order.game) {
            Ok(row) => say("row", &row),
            Err(error) => say("error", &error),
        }
    }
    Ok(())
}
