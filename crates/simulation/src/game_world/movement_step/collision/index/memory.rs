use super::CollisionIndex;

impl CollisionIndex {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{hash, vector};
        let mut bytes =
            vector(&self.slots) + vector(&self.indices) + self.land_counts.0.storage_bytes();
        for cells in &self.cells {
            bytes += cells.grid.storage_bytes()
                + vector(&cells.free)
                + vector(&cells.bodies)
                + cells.bodies.iter().map(vector).sum::<usize>();
        }
        bytes
            + self.owners.storage_bytes()
            + self
                .stamps
                .iter()
                .map(|s| hash(&s.tiles) + vector(&s.bodies))
                .sum::<usize>()
    }
}
