//! The waypoints a player queued for their units.
use aoe_core::{EntityId, PlayerId};
use aoe_protocol::{GameplayUnitState, MoveQueue};
use aoe_simulation::{GameUnit, GameWorld};
use rayon::prelude::*;

/// The units of a whole view as `viewer` may see them, in the order given, and
/// the queued moves of the viewer's own among them.
pub(in crate::gameplay) fn whole_units(
    world: &GameWorld,
    viewer: PlayerId,
    units: &[GameUnit],
) -> (Vec<GameplayUnitState>, Vec<MoveQueue>) {
    aoe_simulation::workers::join(
        units.len() >= 256,
        || {
            aoe_simulation::workers::collect(
                units.par_iter().with_min_len(64).map(|unit| {
                    crate::gameplay::economy::unit_state(world, unit).for_viewer(viewer)
                }),
                64,
            )
        },
        || {
            aoe_simulation::workers::collect(
                units
                    .par_chunks(256)
                    .map(|part| move_queues(world, viewer, part.iter().map(|u| u.id))),
                1,
            )
            .into_iter()
            .flatten()
            .collect()
        },
    )
}

pub(in crate::gameplay) fn move_queues(
    world: &GameWorld,
    viewer: PlayerId,
    ids: impl Iterator<Item = EntityId>,
) -> Vec<aoe_protocol::MoveQueue> {
    destinations(
        world,
        ids.filter(|id| {
            world
                .unit(*id)
                .is_some_and(|u| u.player == viewer && u.hp > 0)
        }),
    )
}

/// The queued destinations of units already known to belong to the viewer.
pub(super) fn destinations(
    world: &GameWorld,
    ids: impl Iterator<Item = EntityId>,
) -> Vec<aoe_protocol::MoveQueue> {
    ids.filter_map(|entity_id| {
        let markers = world.movement_waypoints(entity_id);
        if markers.is_empty() {
            return None;
        }
        let mut attack_move_mask = 0;
        let mut destinations = Vec::with_capacity(markers.len());
        let mut order_ids = Vec::with_capacity(markers.len());
        for (index, marker) in markers.into_iter().enumerate() {
            if marker.attack_move {
                attack_move_mask |= 1_u16.checked_shl(index as u32).unwrap_or(0);
            }
            destinations.push(marker.position);
            order_ids.push(marker.order_id);
        }
        Some(aoe_protocol::MoveQueue {
            entity_id,
            destinations,
            attack_move_mask,
            order_ids,
        })
    })
    .collect()
}
