//! Friends who stand closer than bodies fit are no wall to a soldier on the
//! march: he passes them, but his place is never among them. As a wall they held
//! whole armies in the crowd they were gathered in, and every army behind (#1669).
use crate::{GameUnit, GameWorld, UnitTask};
use aoe_core::{TileCoord, WorldPosition};

impl GameWorld {
    /// Where the march of the unit at `index` ends for it, if it marches.
    fn march_end(&self, index: usize) -> Option<WorldPosition> {
        let stored = &self.units[index];
        let unit = &stored.state;
        if unit.task != UnitTask::Moving || unit.attack_target.is_some() || unit.kind.is_naval() {
            return None;
        }
        self.formation_destination_slot(unit.id)
            .or_else(|| stored.order.map(|order| order.destination))
    }

    /// Whether the unit at `index` marches on beyond the overfull `tile` and
    /// only its player's own bodies are read there.
    pub(super) fn marches_through(&self, index: usize, tile: TileCoord) -> bool {
        let player = self.units[index].state.player;
        self.march_end(index)
            .is_some_and(|end| end.tile_floor() != tile)
            && self
                .collisions
                .crowd(tile, false)
                .all(|id| self.units[self.collisions.unit_index(id)].state.player == player)
    }

    /// Whether `other`, whom the marching unit at `index` already overlaps, is
    /// a friend at rest it walks away from in the end: its place is elsewhere.
    pub(super) fn leaves_friend(&self, index: usize, other: &GameUnit) -> bool {
        let unit = &self.units[index].state;
        let apart = i64::from(unit.kind.collision_radius() + other.kind.collision_radius());
        other.player == unit.player
            && !other.moving
            && !other.working()
            && self.march_end(index).is_some_and(|end| {
                let x = i64::from(end.x) - i64::from(other.position.x);
                let y = i64::from(end.y) - i64::from(other.position.y);
                x * x + y * y >= apart * apart
            })
    }
}
