//! Keep soldiers that move together close in memory after a load.
use crate::GameWorld;
use aoe_core::ChunkCoord;

impl GameWorld {
    pub(crate) fn move_bucket(&mut self, index: usize, bucket: ChunkCoord) {
        let _span = self
            .planning_probe
            .as_ref()
            .and_then(|probe| probe.movement_span("index_chunks"));
        let old = self.units[index].bucket;
        self.quiet_arrival(index, bucket);
        let slot = self.units[index].bucket_slot;
        if self.chunks.get(&old).is_none() {
            return;
        }
        // `swap_remove` puts the bucket's last unit into the vacated slot.
        let owner = self.units[index].living_owner();
        let displaced = self.chunks.swap_remove(old, slot, owner);
        if let Some(displaced_index) = displaced.and_then(|id| self.lookup.get(&id).copied()) {
            self.units[displaced_index].bucket_slot = slot;
        }
        let new_slot = self.chunks.push(bucket, self.units[index].state.id, owner);
        self.units[index].bucket = bucket;
        self.units[index].bucket_slot = new_slot;
        if let Some(player) = owner {
            self.wake_formations_by_arrival(bucket, player);
        }
    }

    /// Sets units that act together side by side: the members of a group,
    /// then groups and lone units chunk by chunk. A loaded world has them in
    /// the order of their birth, all over the memory.
    pub(crate) fn gather_units(&mut self) {
        let mut places: Vec<_> = self
            .units
            .iter()
            .enumerate()
            .map(|(at, unit)| {
                let id = unit.state.id;
                let head = unit.formation.unwrap_or(id);
                let chunk = self
                    .lookup
                    .get(&head)
                    .map_or(unit.bucket, |&index| self.units[index].bucket);
                (chunk.y, chunk.x, head, id != head, id, at as u32)
            })
            .collect();
        places.sort_unstable();
        let mut slots: Vec<u32> = places.into_iter().map(|place| place.5).collect();
        self.units.rearrange(&mut slots);
        for at in 0..self.units.len() {
            let unit = self.units[at].state;
            self.lookup.insert(unit.id, at, unit.player);
            self.collisions.reindex(unit.id, at);
        }
    }
}
