//! What a viewer may see. It belongs to one session: one person can look at
//! the whole live world while every other seat, the AIs and the simulation
//! keep the fog they have.
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_simulation::{GameWorld, TileVisibility};

/// The player a session looks through, and whether fog hides anything from
/// it. Owned state (stock, plans, private reports) always follows `player`.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Sight {
    pub(crate) player: PlayerId,
    /// The whole live world: no fog, no memory of what is no longer there.
    pub(crate) all: bool,
}

impl From<PlayerId> for Sight {
    fn from(player: PlayerId) -> Self {
        Self { player, all: false }
    }
}

impl Sight {
    /// The sight of a session in `world`: a scenario made without fog shows
    /// everything to everyone.
    pub(super) fn of(world: &GameWorld, player: PlayerId, everything: bool) -> Self {
        Self {
            player,
            all: everything || world.fog_disabled(),
        }
    }

    pub(super) fn tile(self, world: &GameWorld, tile: TileCoord) -> bool {
        self.all || world.visibility(self.player, tile) == TileVisibility::Visible
    }

    /// `owner` is the unit's own player, who always sees it on the map.
    pub(super) fn unit(self, world: &GameWorld, owner: PlayerId, id: EntityId) -> bool {
        world.unit_visible_to(if self.all { owner } else { self.player }, id)
    }

    pub(super) fn footprint(self, world: &GameWorld, footprint: TileRect) -> bool {
        self.all || world.building_visible_to(self.player, footprint)
    }

    /// Changes whenever what this sight shows of the ground may have; seeing
    /// everything never does.
    pub(super) fn revision(self, world: &GameWorld) -> u64 {
        if self.all {
            0
        } else {
            world.player_vision_revision(self.player)
        }
    }
}
