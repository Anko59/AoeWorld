//! Whether one more melee attacker finds a place round a target.
use super::*;

/// What is left round a target.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::game_world::combat) enum Room {
    Free,
    /// Legal places, all of them taken or closed off: a soldier pressed forward by his
    /// comrades still joins the crowd round it.
    Taken,
    /// No place a body could stand on and walk to.
    Nowhere,
}

impl GameWorld {
    /// `melee_positions(unit, range, goal).any(interaction_point_free)` without
    /// building or sorting the list: the first free legal spot ends the scan.
    pub(super) fn melee_position_free(
        &self,
        unit: &crate::GameUnit,
        range: i64,
        goal: &Goal,
    ) -> bool {
        match self.melee_room(unit, range, goal) {
            Room::Free => true,
            Room::Taken => self.crowded_melee_contact(unit.id, goal),
            Room::Nowhere => false,
        }
    }

    /// Apart from the asker's own body and reservation, which block nobody
    /// but others, the answer is the same for everybody of his player and
    /// kind on the same connected ground. At a building it is his own: whether
    /// the comrades there close a place off depends on where he stands.
    pub(in crate::game_world::combat) fn melee_room(
        &self,
        unit: &crate::GameUnit,
        range: i64,
        goal: &Goal,
    ) -> Room {
        #[cfg(test)]
        self.combat
            .room_scans
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = unit.id;
        let vouched = std::cell::Cell::new(false);
        let valid = |at: WorldPosition| {
            goal.distance_squared(at) <= range * range
                && self.config.valid_ground_position(at)
                && !self.economy.blocked_tiles.contains(&at.tile_floor())
                && self
                    .unit_tile_passable(unit.kind, at.tile_floor(), &|| false)
                    .unwrap_or(false)
                && self.body_position_clear(unit.kind, at)
                && self.ring_point_reachable(unit, goal, at, &vouched)
        };
        // For a nearby wall an idle soldier needs an open approach,
        // not just room at the far end of a packed rank. Check again on
        // the next look as the rank moves. Ordered attacks still detour.
        let near_wall = matches!(goal, Goal::Building(_))
            && goal.distance_squared(unit.position)
                <= (2 * i64::from(FIXED_SUBUNITS_PER_TILE)).pow(2);
        let scan = |points: Vec<WorldPosition>| {
            let mut any_valid = false;
            for at in points {
                // A free point is legal by definition (`interaction_point_free`
                // repeats every other legality test), so only a taken one
                // needs the separate legality check.
                if goal.distance_squared(at) <= range * range {
                    if self.interaction_point_free(id, at)
                        && self.ring_point_reachable(unit, goal, at, &vouched)
                        && (!near_wall
                            || self.clear_edge(self.lookup[&id], unit.position, at, false))
                        && !self.closed_off(unit, goal, at)
                    {
                        return Room::Free;
                    }
                    any_valid = any_valid || valid(at);
                }
            }
            if any_valid {
                Room::Taken
            } else {
                Room::Nowhere
            }
        };
        let ring = match goal {
            Goal::Building(rect) => perimeter_positions(*rect, unit.kind),
            Goal::Unit(at, target_radius) => circle_positions(
                *at,
                (unit.kind.collision_radius() + target_radius + 8).min(range as i32),
            ),
        };
        match (scan(ring), goal) {
            (Room::Nowhere, Goal::Unit(at, _)) => scan(circle_positions(*at, range as i32)),
            // No side in reach yet: the order looks for a way in, or a breach.
            (Room::Nowhere, Goal::Building(_)) => Room::Free,
            (room, _) => room,
        }
    }
}
