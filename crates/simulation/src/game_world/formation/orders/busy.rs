//! A shift order for members that already run an order of their own.
use super::*;

impl GameWorld {
    /// Members that left the group to fight, or follow another group, still
    /// run an order: a queued leg waits behind it in their own FIFO instead of
    /// replacing it. Those members leave `ids`, so the caller starts the leg
    /// only for the rest; true when any did.
    pub(super) fn queue_behind_busy_members(
        &mut self,
        ids: &mut Vec<EntityId>,
        destination: WorldPosition,
        attack_move: bool,
    ) -> Result<bool, EconomyError> {
        let busy: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&id| self.queued_move_active(id))
            .collect();
        if busy.is_empty() {
            return Ok(false);
        }
        let width = Self::move_queue_width();
        if busy.iter().any(|&id| {
            self.move_queues
                .get(&id)
                .map_or(1, |queue| queue.pending.len() + 1)
                + self.formation_queue_summary(id).map_or(0, |(_, n)| n)
                >= width
        }) {
            return Err(EconomyError::OrderTooLarge);
        }
        let marker = self.shared_waypoint(destination, attack_move);
        for &id in &busy {
            self.move_queues
                .entry(id)
                .or_default()
                .pending
                .push_back(marker);
            self.vassal_player_override(id);
        }
        ids.retain(|id| !busy.contains(id));
        Ok(true)
    }
}
