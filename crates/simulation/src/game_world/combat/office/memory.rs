//! What the held battles take in memory (`retained_memory_bytes`).
use super::Held;
use crate::game_world::changes::memory::{tree, vector};

impl Held {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.members.storage_bytes()
            + self.no_clash.storage_bytes()
            + tree(&self.places)
            + tree(&self.battles)
            + self
                .battles
                .values()
                .map(|b| tree(&b.members) + vector(&b.places))
                .sum::<usize>()
    }
}
