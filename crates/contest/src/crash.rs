//! A mind that panics loses its game, and only that. A panic of the game itself ends the run.
//! Whoever ends the whole process is dealt with in `workers.rs`.
use crate::{arena::Who, watch};
use aoe_simulation::{
    CaptainMind, CaptainPlan, CaptainView, GeneralMind, GeneralPlan, GeneralView, RecruitView,
    UnitKind,
};
use std::{
    fmt::Debug,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Set once the mind of a side has panicked.
#[derive(Clone, Debug, Default)]
pub(crate) struct Crash(Arc<AtomicBool>);

impl Crash {
    pub fn happened(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// `ask`, or nothing when it panics.
    fn catch<T>(&self, ask: impl FnOnce() -> T) -> Option<T> {
        let answer = catch_unwind(AssertUnwindSafe(ask)).ok();
        if answer.is_none() {
            self.0.store(true, Ordering::Relaxed);
        }
        answer
    }
}

/// More lines than any army needs. The game would spend its time and memory on them.
const LONGEST: usize = 10_000;

/// How many lines an answer has.
trait Answer: Default {
    fn lines(&self) -> usize;
}

impl Answer for CaptainPlan {
    fn lines(&self) -> usize {
        self.split.len() + self.postures.len() + self.orders.len()
    }
}

impl Answer for GeneralPlan {
    fn lines(&self) -> usize {
        self.orders.len()
    }
}

impl Answer for Vec<UnitKind> {
    fn lines(&self) -> usize {
        self.len()
    }
}

impl Answer for bool {
    fn lines(&self) -> usize {
        0
    }
}

/// Stands between the game and a mind.
#[derive(Debug)]
pub(crate) struct Shield<T: ?Sized> {
    who: Who,
    /// None when it could not even be built.
    mind: Option<Arc<T>>,
    crash: Crash,
}

impl<T: ?Sized> Shield<T> {
    pub fn new(who: Who, build: impl FnOnce(Who) -> Arc<T>, crash: &Crash) -> Arc<Self> {
        if watch::is_out(who) {
            crash.0.store(true, Ordering::Relaxed);
        }
        let build = || {
            let _question = watch::Question::to(who);
            build(who)
        };
        let out = crash.happened();
        Arc::new(Self {
            who,
            mind: (!out).then(|| crash.catch(build)).flatten(),
            crash: crash.clone(),
        })
    }

    /// Nobody asks a mind again after its panic.
    fn ask<A: Answer>(&self, question: impl FnOnce(&T) -> A) -> A {
        let mind = self.mind.as_ref().filter(|_| !self.crash.happened());
        let think = |mind: &Arc<T>| {
            self.crash.catch(|| {
                let _question = watch::Question::to(self.who);
                let answer = question(mind);
                assert!(answer.lines() <= LONGEST, "the answer is too long");
                answer
            })
        };
        mind.and_then(think).unwrap_or_default()
    }
}

impl CaptainMind for Shield<dyn CaptainMind> {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        self.ask(|mind| mind.command(view))
    }

    fn recruit(&self, view: &RecruitView) -> Vec<UnitKind> {
        self.ask(|mind| mind.recruit(view))
    }

    fn watches_march(&self) -> bool {
        self.ask(|mind| mind.watches_march())
    }
}

impl GeneralMind for Shield<dyn GeneralMind> {
    fn command(&self, view: &GeneralView) -> GeneralPlan {
        self.ask(|mind| mind.command(view))
    }
}

/// Play a game. A panic that no mind caused becomes an error, which names the game and ends the
/// run.
pub(crate) fn named<T, E: std::fmt::Display>(
    name: impl FnOnce() -> String,
    play: impl FnOnce() -> Result<T, E>,
) -> Result<T, String> {
    let played = catch_unwind(AssertUnwindSafe(play));
    let error = match played {
        Ok(Ok(row)) => return Ok(row),
        Ok(Err(error)) => error.to_string(),
        Err(cause) => {
            let text = cause.downcast_ref::<&str>().copied();
            let text = text.or_else(|| cause.downcast_ref::<String>().map(String::as_str));
            format!("the game panicked: {}", text.unwrap_or("no message"))
        }
    };
    Err(format!("{}: {error}", name()))
}
