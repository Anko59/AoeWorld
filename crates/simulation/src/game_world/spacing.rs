//! Fallback separation and convoy spacing; movement does the primary avoidance.
use super::{GameWorld, GameWorldError};
use crate::game_world::combat::in_building_contact;
use aoe_core::{ChunkCoord, EntityId, TileCoord, WorldPosition};

mod cells;
mod destinations;
pub(crate) use destinations::Destinations;
mod idle;
pub(crate) use idle::IdleSpacing;

const PUSH: i64 = 32; // at most 45 subunits diagonally, once per four ticks

impl GameWorld {
    pub(crate) fn refresh_spacing_order(&mut self, id: EntityId) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let tile = self.units[index].state.position.tile_floor();
        if self.units[index].formation.is_some() || self.units[index].order.is_some() {
            self.idle_spacing.remove(id, tile);
        } else if self.units[index].state.hp > 0 && !self.embarked(id) {
            self.idle_spacing.insert(id, tile);
        }
    }

    pub(crate) fn advance_spacing(&mut self, changed: &mut Vec<EntityId>) {
        self.finish_spacing_orders(changed);
        // Only actual radius overlaps receive bounded spawn correction.
        // Tile membership selects candidates, never a required unit spacing.
        let mut indices = self
            .idle_spacing
            .take_candidates((self.tick.0 % 4) as usize)
            .into_iter()
            .filter_map(|id| self.lookup.get(&id).copied())
            .collect::<Vec<_>>();
        indices.sort_unstable();
        self.advance_spacing_indices(changed, indices);
    }

    pub(super) fn advance_spacing_indices(
        &mut self,
        changed: &mut Vec<EntityId>,
        indices: impl IntoIterator<Item = usize>,
    ) {
        #[cfg(test)]
        {
            self.idle_spacing.inspected_units = 0;
        }
        for index in indices {
            #[cfg(test)]
            {
                self.idle_spacing.inspected_units += 1;
            }
            let unit = self.units[index].state;
            if unit.hp == 0
                || self.trebuchet_anchored(&unit)
                || self.units[index].order.is_some()
                || self.units[index].formation.is_some()
                || self
                    .melee_building_assault(&unit)
                    .is_some_and(|goal| in_building_contact(goal, unit.position))
                || u64::from(unit.id.0) % 4 != self.tick.0 % 4
            {
                continue;
            }
            let (mut x, mut y) = (0, 0);
            for id in self.spacing_neighbours(
                unit.position,
                self.tick.0.wrapping_add(u64::from(unit.id.0)),
            ) {
                if id == unit.id {
                    continue;
                }
                let Some(&other_index) = self.lookup.get(&id) else {
                    continue;
                };
                let other = &self.units[other_index];
                let yield_to_mover = other.order.is_some()
                    && other.state.moving
                    && other.state.player == unit.player
                    && !unit.kind.is_naval()
                    && unit.task == crate::UnitTask::Gathering;
                if other.state.hp == 0 || (other.order.is_some() && !yield_to_mover) {
                    continue;
                }
                let (mut dx, mut dy) = delta(unit.position, other.state.position);
                let clearance =
                    i64::from(unit.kind.collision_radius() + other.state.kind.collision_radius());
                let preferred = clearance + if yield_to_mover { 96 } else { 0 };
                if unit.kind.is_naval() != other.state.kind.is_naval()
                    || dx * dx + dy * dy >= preferred * preferred
                {
                    continue;
                }
                if dx == 0 && dy == 0 {
                    // Antisymmetric integer directions break perfect overlaps.
                    let low = unit.id.0.min(id.0);
                    let high = unit.id.0.max(id.0);
                    let pair = low.wrapping_mul(0x9e3779b9) ^ high.wrapping_mul(0x85ebca6b);
                    let direction = [(1, 0), (1, 1), (0, 1), (-1, 1)][pair as usize % 4];
                    let sign = if unit.id < id { 1 } else { -1 };
                    (dx, dy) = (direction.0 * sign, direction.1 * sign);
                }
                let scale = dx.abs().max(dy.abs());
                x += dx * PUSH / scale;
                y += dy * PUSH / scale;
            }
            let (x, y) = (x.clamp(-PUSH, PUSH) as i32, y.clamp(-PUSH, PUSH) as i32);
            if (x, y) == (0, 0) {
                continue;
            }
            // Try the combined push and then each axis: walls and resource
            // footprints constrain separation; they never become penetrable.
            for (dx, dy) in [(x, y), (x, 0), (0, y)] {
                if (dx, dy) == (0, 0) {
                    continue;
                }
                let at = WorldPosition::new(unit.position.x + dx, unit.position.y + dy);
                if !self.separation_clear(index, at) {
                    continue;
                }
                self.units[index].state.previous_position = unit.position;
                self.units[index].state.position = at;
                let after = self.units[index].state;
                self.track_unit_step(unit.id, unit.position.tile_floor(), &after);
                if self.units[index].bucket != ChunkCoord::from_position(at) {
                    self.move_bucket(index, ChunkCoord::from_position(at));
                }
                if unit.position.tile_floor() != at.tile_floor() {
                    self.update_unit_vision(unit.id);
                }
                changed.push(unit.id);
                break;
            }
        }
    }

    pub(super) fn finish_spacing_orders(&mut self, changed: &[EntityId]) {
        // Re-enrol finished movers before selecting the bounded idle batch.
        for &id in changed {
            if self.movement_order(id).is_none() {
                self.index_destination(id);
            }
        }
    }

    fn separation_clear(&self, index: usize, at: WorldPosition) -> bool {
        let unit = self.units[index].state;
        let tile = at.tile_floor();
        if self.economy.gatherers.get(&unit.id).is_some_and(|task| {
            unit.task == crate::UnitTask::Gathering
                && task
                    .work_position
                    .is_some_and(|spot| super::movement_step::slots::squared(at, spot) > 153 * 153)
        }) {
            return false;
        }
        if !self.body_position_clear(unit.kind, at)
            || !self.collision_sweep(index, unit.position, at, false, true)
            || !self.building_step_clear(unit.position.tile_floor(), tile)
            || !self
                .unit_step_clear(unit.kind, unit.position.tile_floor(), tile)
                .unwrap_or(false)
        {
            return false;
        }
        // A working villager must remain adjacent to its resource; packed
        // footprints can limit the achievable spacing without cancelling work.
        self.work_separation_clear(unit.id, tile) && self.work_position_preserved(unit.id, at)
    }
}
fn delta(a: WorldPosition, b: WorldPosition) -> (i64, i64) {
    (
        i64::from(a.x) - i64::from(b.x),
        i64::from(a.y) - i64::from(b.y),
    )
}
