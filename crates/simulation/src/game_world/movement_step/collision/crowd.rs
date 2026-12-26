//! Friends at rest are no wall to an army on the march: a soldier they hold up
//! passes them, but his place is never among them. As a wall they held whole
//! armies in the crowd they were gathered in, and every army behind (#1669).
use crate::{GameUnit, GameWorld, UnitTask};
use aoe_core::{TileCoord, WorldPosition};

impl GameWorld {
    /// The place in its army that the unit at `index` marches to, if it does.
    /// One who walks alone finds his way round others, as before.
    fn march_end(&self, index: usize) -> Option<WorldPosition> {
        let unit = &self.units[index].state;
        if unit.task != UnitTask::Moving || unit.attack_target.is_some() || unit.kind.is_naval() {
            return None;
        }
        self.formation_destination_slot(unit.id)
    }

    /// Whether the unit at `index` marches on beyond the overfull `tile` and
    /// only its player's own bodies are read there.
    pub(super) fn marches_through(&self, index: usize, tile: TileCoord) -> bool {
        let player = self.units[index].state.player;
        self.march_end(index)
            .is_some_and(|end| end.tile_floor() != tile)
            && self.collisions.crowd_of(tile, player)
    }

    /// Whether `other` is a friend at rest whom the marching unit at `index`
    /// leaves behind: its place is elsewhere. A crowd at rest spreads out, so
    /// the tiles round it are full too, though none counts as overfull. Asked
    /// only of a soldier who has been held up for a while.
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
