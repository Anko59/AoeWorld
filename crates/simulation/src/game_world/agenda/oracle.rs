//! The wake oracle (#1524 W1): a read-only check that no unit with a movement
//! order is lost. Compiled for tests only: tests call it, and the tests of
//! Tasks 2 to 6 of #1780 call it every 64 ticks.
use super::Phase;
use crate::game_world::GameWorld;
use aoe_core::EntityId;

impl GameWorld {
    /// Every unit with a movement order that nothing will visit again, with
    /// why, in id order. (a) A unit with an order is awake, asleep on a live
    /// wake, riding, or in a group that is active, parked on a watch, or
    /// dozing on a live wake. (b) No live wake is in the past. (c) A carrier
    /// is also a mover: active, waiting or on a live wake no later than its
    /// riding group's (Task 11 of #1780).
    pub(crate) fn wake_oracle(&self) -> Vec<(EntityId, &'static str)> {
        let now = self.tick.0;
        let mut faults = Vec::new();
        for unit in &self.units {
            let id = unit.state.id;
            if unit.order.is_none() {
                continue;
            }
            if let Some(leader) = unit.formation {
                if self.formations.get(&leader).is_none() {
                    faults.push((id, "its group is gone"));
                } else if let Some(why) = self.group_wake_fault(leader) {
                    faults.push((id, why));
                } else if leader == id
                    && let Some(why) = self.carrier_wake_fault(id)
                {
                    faults.push((id, why));
                }
                continue;
            }
            if self.active_movers.contains(id) || self.formations.waiting.contains(id) {
                continue;
            }
            let wake = self
                .agenda
                .due(Phase::Mover, id)
                .or_else(|| self.rides.wake_of(id));
            match wake {
                None => faults.push((id, "no wake")),
                Some(due) if due < now => faults.push((id, "wake in the past")),
                Some(_) => {}
            }
        }
        faults.sort_unstable_by_key(|&(id, _)| id);
        faults
    }
}
