//! A mind that panics loses its game, and only that. A panic of the game itself ends the run.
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

/// Stands between the game and a mind.
#[derive(Debug)]
pub(crate) struct Shield<T: ?Sized> {
    /// None when it could not even be built.
    mind: Option<Arc<T>>,
    crash: Crash,
}

impl<T: ?Sized> Shield<T> {
    pub fn new(build: impl FnOnce() -> Arc<T>, crash: &Crash) -> Arc<Self> {
        Arc::new(Self {
            mind: crash.catch(build),
            crash: crash.clone(),
        })
    }

    /// Nobody asks a mind again after its panic.
    fn ask<A: Default>(&self, question: impl FnOnce(&T) -> A) -> A {
        let mind = self.mind.as_ref().filter(|_| !self.crash.happened());
        mind.and_then(|mind| self.crash.catch(|| question(mind)))
            .unwrap_or_default()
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
