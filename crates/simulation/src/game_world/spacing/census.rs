//! What the turns of the spacing phase decided and what each kind tried.
//! Diagnostics only: never hashed, never saved and never read by a decision.
use super::Separation;
use std::collections::BTreeMap;

/// Gatherers apart: they take their own short way. Then idle bodies that see
/// only part of a stack, and the others by their decision.
const KINDS: [&str; 5] = ["gatherer", "stack", "still", "stepped", "blocked"];

/// One body's decision, and what it took.
pub(super) struct Turn {
    pub(super) decision: Separation,
    /// Whether it saw every body near it.
    pub(super) complete: bool,
    pub(super) working: bool,
    /// Steps judged, the squeezing ones included.
    pub(super) tries: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Census {
    turns: [u64; KINDS.len()],
    tries: [u64; KINDS.len()],
    pub(super) rounds: u64,
}

impl Census {
    pub(super) fn note(&mut self, turn: &Turn) {
        let kind = match turn.decision {
            _ if turn.working => 0,
            _ if !turn.complete => 1,
            Separation::Still => 2,
            Separation::Step(..) => 3,
            Separation::Blocked => 4,
        };
        self.turns[kind] += 1;
        self.tries[kind] += u64::from(turn.tries);
    }

    pub(crate) fn report(&self, counters: &mut BTreeMap<String, u64>) {
        for (kind, name) in KINDS.iter().enumerate() {
            counters.insert(format!("spacing_turns_{name}"), self.turns[kind]);
            counters.insert(format!("spacing_tries_{name}"), self.tries[kind]);
        }
        counters.insert("spacing_rounds".to_owned(), self.rounds);
    }
}
