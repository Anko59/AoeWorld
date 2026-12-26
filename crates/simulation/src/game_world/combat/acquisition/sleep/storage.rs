use super::{ChunkCoord, PlayerId, Quiet};
use crate::game_world::changes::memory::{set, tree, vector};

impl Quiet {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.awake.storage_bytes()
            + self.roaming.storage_bytes()
            + self.parked.storage_bytes()
            + self.jobs.storage_bytes()
            + self
                .jobs
                .values()
                .map(|job| vector(&job.chunks))
                .sum::<usize>()
            + tree(&self.chunks)
            + self.chunks.values().map(set).sum::<usize>()
            + self.alarmed.capacity() * size_of::<(ChunkCoord, PlayerId)>()
    }
}
