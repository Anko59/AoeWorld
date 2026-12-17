//! Repathing archers in one volley test the same tile centres. During
//! read-only prefetch land units with the same radius see the same bodies
//! and reservations, except that each ignores its own. Only share a
//! rejection when the new caller cannot have been the blocker.
use crate::game_world::movement_step::{CellHasher, tile_key};
use crate::{GameUnit, GameWorld};
use aoe_core::WorldPosition;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;

/// Lives inside one prefetch task. A different radius replaces the entry.
/// Neither world changes nor the serial reservation pass can see this map.
#[derive(Default)]
pub(in crate::game_world::combat) struct Blocked(HashMap<u64, i32, BuildHasherDefault<CellHasher>>);

impl GameWorld {
    /// The caller passes only tile centres. Ship spacing and attacks that
    /// share a footprint have additional exceptions, so always query those
    /// individually.
    pub(super) fn firing_check<'a>(
        &'a self,
        unit: &'a GameUnit,
        batch: Option<&'a mut Blocked>,
    ) -> impl FnMut(WorldPosition) -> bool + 'a {
        let id = unit.id;
        let mut batch =
            batch.filter(|_| !unit.kind.is_naval() && self.melee_building_assault(unit).is_none());
        let positions = batch
            .as_ref()
            .map(|_| self.reserved_positions(id))
            .unwrap_or_default();
        let radius = unit.kind.collision_radius();
        move |at| {
            let Some(blocked) = batch.as_deref_mut() else {
                return self.interaction_point_free(id, at);
            };
            let key = tile_key(at.tile_floor());
            // With equal radii, either the caller's centre or its order or
            // work spot must be within two radii to block an earlier caller.
            let near = |p: WorldPosition| {
                p.x.abs_diff(at.x) < (2 * radius) as u32 && p.y.abs_diff(at.y) < (2 * radius) as u32
            };
            if blocked.0.get(&key) == Some(&radius)
                && !near(unit.position)
                && !positions.into_iter().flatten().any(near)
            {
                return false;
            }
            if !self.interaction_static_clear(unit.kind, at) {
                return false;
            }
            if self.destination_point_reserved(at, id)
                || self.position_occupied(self.lookup[&id], at, true)
            {
                blocked.0.insert(key, radius);
                return false;
            }
            true
        }
    }
}
