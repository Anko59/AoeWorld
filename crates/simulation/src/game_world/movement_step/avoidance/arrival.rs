//! The last steps to a goal that another body holds: a free place beside it.
use super::delta;
use crate::{GameWorld, MovementOrder, UnitTask};

impl GameWorld {
    pub(crate) fn arrival_slot_occupied(&self, index: usize) -> bool {
        self.local_retry(self.units[index].state.id)
            && self.can_adjust_arrival(index)
            && self.units[index].order.is_some_and(|order| {
                let (dx, dy) = delta(self.units[index].state.position, order.destination);
                dx.abs().max(dy.abs()) <= 8 * 1024
                    && self
                        .destination_point_reserved(order.destination, self.units[index].state.id)
            })
    }

    pub(in crate::game_world::movement_step) fn can_adjust_arrival(&self, index: usize) -> bool {
        let unit = self.units[index].state;
        if unit.task != UnitTask::Moving
            || self.economy.gatherers.contains_key(&unit.id)
            || self.economy.builders.contains_key(&unit.id)
            || self.economy.garrison_orders.contains_key(&unit.id)
            || self.combat.attackers.contains_key(&unit.id)
            || self.hunting_target(unit.id).is_some()
        {
            return false;
        }
        true
    }

    pub(super) fn refine_free_arrival(
        &mut self,
        index: usize,
        order: &mut MovementOrder,
        boxed: &mut bool,
    ) -> bool {
        let unit = self.units[index].state;
        let (x, y) = delta(unit.position, order.destination);
        if !self.can_adjust_arrival(index)
            || x.abs().max(y.abs()) > 2 * 1024
            || (self.units[index].obstruction.is_none_or(|o| o.blocked < 48)
                && !self.destination_point_reserved(order.destination, unit.id)
                && !self.position_occupied(index, order.destination, true))
        {
            return false;
        }
        let Some(mut path) = self.local_free_arrival_route(index, order.destination, boxed) else {
            return false;
        };
        let Some(destination) = path.back().copied() else {
            return false;
        };
        let Some(waypoint) = path.pop_front() else {
            return false;
        };
        self.clear_planner(index);
        self.units[index].route = path;
        order.origin = unit.position;
        order.waypoint = waypoint;
        order.destination = destination;
        order.target_tile = destination.tile_floor();
        order.travelled = 0;
        let (x, y) = delta(waypoint, unit.position);
        order.segment_length = crate::game_path::segment_length(x, y);
        self.units[index].order = Some(*order);
        self.index_destination(unit.id);
        true
    }

    pub(crate) fn replace_occupied_arrival(&mut self, index: usize) {
        let _span = self.fine_span("arrival_search");
        // A detached recovery still belongs to its group. Reissuing an
        // ordinary move here would leave that group and discard its final slot.
        // The corridor's rejoin/recovery logic owns its temporary endpoint.
        if self.units[index].formation.is_some() || !self.arrival_slot_occupied(index) {
            return;
        }
        let id = self.units[index].state.id;
        let Some(order) = self.units[index].order else {
            return;
        };
        let destination = order.destination;
        let Ok(free) = self.free_arrival_destination(id, destination) else {
            return;
        };
        if free == destination {
            return;
        }
        // A local replacement must preserve the player's remaining shift queue.
        let queue = self.move_queues.remove(&id);
        let obstruction = self.units[index].obstruction;
        let _ = self.issue_task_move(id, free);
        self.units[index].obstruction = obstruction;
        if let Some(queue) = queue {
            self.move_queues.insert(id, queue);
        }
    }
}
