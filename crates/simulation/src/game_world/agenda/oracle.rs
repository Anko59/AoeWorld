//! The wake oracle (#1524 W1): a read-only check that no unit with a movement
//! order is lost. Cheap and never called by the tick; tests and the movement
//! readings call it every 64 ticks.
use super::Phase;
use crate::game_world::GameWorld;
use aoe_core::EntityId;

impl GameWorld {
    /// Every unit with a movement order that nothing will visit again, with
    /// why, in id order. (a) A unit with an order is awake, asleep on a live
    /// wake, riding, or in a group that exists. (b) No live wake is in the
    /// past.
    #[allow(dead_code)] // called by the readings of Tasks 2 to 6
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
