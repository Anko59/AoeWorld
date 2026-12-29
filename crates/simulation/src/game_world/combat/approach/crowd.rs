//! A capped search remembers which tiles it tested in range. A later
//! search with the same ground and geometry checks those tiles against
//! current firing or contact positions before repeating the walk.
use super::{AttackSearch, FiringArea, Goal, Sealed};
use crate::{GameUnit, GameWorld, GameWorldError, UnitKind};
use aoe_core::{TileCoord, WorldPosition};

#[derive(Debug)]
pub(crate) struct Crowd {
    ground: Sealed,
    kind: UnitKind,
    goal: Goal,
    min: i64,
    offsets: Box<[(i16, i16)]>,
}

// Each expansion moves at most one tile along either axis.
const _: () = assert!(super::MAX_ATTACK_SEARCH_TILES < i16::MAX as usize);

impl Crowd {
    pub(super) fn new(
        ground: Sealed,
        kind: UnitKind,
        goal: Goal,
        min: i64,
        offsets: Vec<(i16, i16)>,
    ) -> Self {
        Self {
            ground,
            kind,
            goal,
            min,
            offsets: offsets.into_boxed_slice(),
        }
    }

    pub(super) fn still_full(
        &self,
        world: &GameWorld,
        unit: &GameUnit,
        goal: &Goal,
        ranges: (i64, i64),
        mut free: impl FnMut(WorldPosition) -> bool,
    ) -> bool {
        // Only the initial heap entry uses the exact attacker position.
        // It is always popped first. After that only the tile matters.
        let from = self.ground.from;
        self.goal == *goal
            && self.kind == unit.kind
            && ranges == (self.min, self.ground.range)
            && from == unit.position.tile_floor()
            && world.combat.ground.unchanged(&self.ground)
            && self.offsets.iter().all(|&(dx, dy)| {
                let tile = TileCoord::new(from.x + i32::from(dx), from.y + i32::from(dy));
                WorldPosition::from_tile_center(tile).is_ok_and(|at| !free(at))
            })
    }
}

impl GameWorld {
    /// Always refresh the target-side region proof and firing point.
    pub(super) fn far_search(
        &self,
        unit: &GameUnit,
        goal: &Goal,
        min: i64,
        range: i64,
        sealed: Option<Sealed>,
    ) -> Result<AttackSearch, GameWorldError> {
        let destination =
            self.firing_area_destination(unit, goal, min, range, FiringArea::FarApproach)?;
        Ok(AttackSearch {
            far: true,
            sealed,
            ..AttackSearch::to(destination, false)
        })
    }
}

#[cfg(test)]
mod tests;
