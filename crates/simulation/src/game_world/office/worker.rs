//! A deadline belongs to the simulation, not the worker. Between capture and
//! apply a worker owns the immutable input. Applying never waits for the pool.
use std::sync::{Arc, OnceLock};

/// A batch with one office has no work to distribute.
pub(crate) fn map_due<I: Sync, O: Send>(
    items: &[I],
    decide: impl Fn(&I) -> O + Send + Sync,
) -> Vec<O> {
    match items {
        [] => Vec::new(),
        [one] => vec![decide(one)],
        _ => crate::game_world::parallel::par_map_each(items, decide),
    }
}

pub(crate) struct DecisionJob<I, O> {
    shared: Arc<(I, OnceLock<O>)>,
    decide: fn(&I) -> O,
}

impl<I: Send + Sync + 'static, O: Clone + Send + Sync + 'static> DecisionJob<I, O> {
    pub(crate) fn start(input: I, decide: fn(&I) -> O, _background: bool) -> Self {
        let shared = Arc::new((input, OnceLock::new()));
        #[cfg(not(target_arch = "wasm32"))]
        if _background && crate::game_world::parallel::background_available() {
            // A late worker does not keep a finished tick's view alive.
            let pending = Arc::downgrade(&shared);
            rayon::spawn_fifo(move || {
                if let Some(view) = pending.upgrade() {
                    let _ = view.1.set(decide(&view.0));
                }
            });
        }
        Self { shared, decide }
    }

    pub(crate) fn finish(self) -> O {
        // Both paths decide from the same frozen input. Worker arrival can
        // change where the CPU work happens, and never changes the actions.
        self.shared
            .1
            .get()
            .cloned()
            .unwrap_or_else(|| (self.decide)(&self.shared.0))
    }
}
