//! A selection owns its frontier only while its immediate legs are issued.
use super::*;
use std::collections::{BTreeSet, VecDeque};

/// Land and water have separate connectivity. Within each, inspect each
/// candidate once, checking the current member's radius and live reservations.
pub struct SelectionSlots {
    pub(crate) click: WorldPosition,
    limit: usize,
    fronts: [Frontier; 2],
}

#[derive(Default)]
struct Frontier {
    seen: BTreeSet<TileCoord>,
    queue: VecDeque<TileCoord>,
    candidates: Vec<WorldPosition>,
}

impl SelectionSlots {
    pub fn new(click: WorldPosition, members: usize) -> Self {
        Self {
            click,
            // Allow one full tile per large body and room for occupied ground.
            // Keep the single-order search area as a floor for crowded clicks.
            limit: 289.max(members.saturating_mul(4)),
            fronts: Default::default(),
        }
    }

    pub(crate) fn next(
        &mut self,
        world: &GameWorld,
        id: EntityId,
    ) -> Result<WorldPosition, GameWorldError> {
        let unit = world.unit(id).ok_or(GameWorldError::UnknownEntity)?;
        let click = world.config.snap_ground_position(self.click);
        let target = click.tile_floor();
        if !world.unit_tile_passable(unit.kind, target, &|| false)?
            || !world.route_tile_admitted(unit.player, target)
        {
            return Err(GameWorldError::InvalidPosition);
        }
        let front = &mut self.fronts[usize::from(unit.kind.is_naval())];
        if front.seen.is_empty() {
            front.seen.insert(target);
            front.queue.push_back(target);
        }
        loop {
            while let Some(at) = front.candidates.pop() {
                if !world.destination_point_reserved(at, id)
                    && world.body_position_clear(unit.kind, at)
                {
                    return Ok(at);
                }
            }
            let Some(tile) = front.queue.pop_front() else {
                // In a sealed or saturated pocket retain the ordinary move's
                // soft arrival fallback without restarting the flood.
                return Ok(click);
            };
            for (dx, dy) in [(-1, 0), (0, -1), (1, 0), (0, 1)] {
                if front.seen.len() >= self.limit {
                    break;
                }
                let next = TileCoord::new(tile.x + dx, tile.y + dy);
                if !front.seen.contains(&next)
                    && WorldPosition::from_tile_center(next)
                        .is_ok_and(|at| world.config.valid_ground_position(at))
                    && world.building_step_clear(tile, next)
                    && world.route_tile_admitted(unit.player, next)
                    && world.unit_step_clear(unit.kind, tile, next)?
                {
                    front.seen.insert(next);
                    front.queue.push_back(next);
                }
            }
            let center = WorldPosition::from_tile_center(tile)?;
            // Small bodies fit four per tile. Prefer the actual click first.
            let center_first = tile == target || unit.kind.collision_radius() > 256;
            if !center_first {
                front.candidates.push(center);
            }
            for (dx, dy) in [(256, 256), (-256, 256), (256, -256), (-256, -256)] {
                front
                    .candidates
                    .push(WorldPosition::new(center.x + dx, center.y + dy));
            }
            if center_first {
                front.candidates.push(center);
            }
        }
    }
}
