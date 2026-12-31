use super::super::captain::distance;
use super::*;

impl GameWorld {
    /// A column finishes when all its delegated Captain marches end. The
    /// General trails the column and need never touch the destination.
    pub(super) fn column_finished(&self, unit: GameUnit, goal: WorldPosition) -> bool {
        let c = &self.economy.generals.commands[&unit.id];
        if c.captains.is_empty() {
            return distance(unit.position, goal) <= (3 * 1024_i64).pow(2)
                || (c.journey == Some(goal) && self.movement_failure(unit.id).is_some());
        }
        let mut sent = false;
        for (&id, &last) in &c.captains {
            // Count only accepted legs. A detached Captain, a successor
            // still joining or an army unable to accept this point cannot
            // veto progress by the rest of the column.
            if c.held.contains(&id)
                || last != Some(goal)
                || self.awaiting_captain(id)
                || self.embarked(id)
            {
                continue;
            }
            if self.economy.captains.armies[&id].owner_march.is_some() {
                return false;
            }
            sent = true;
        }
        sent
    }

    pub(super) fn next_general_leg(&mut self, unit: GameUnit) {
        let Some(c) = self.economy.generals.commands.get_mut(&unit.id) else {
            return;
        };
        let mut remaining = std::mem::take(&mut c.waypoints);
        while let Some(to) = remaining.pop_front() {
            if self
                .issue_general_order(unit.player, unit.id, GeneralOrder::Move(to))
                .is_ok()
            {
                if let Some(c) = self.economy.generals.commands.get_mut(&unit.id) {
                    c.waypoints = remaining;
                }
                return;
            }
        }
        let _ = self.issue_stop(unit.player, unit.id);
    }
}
