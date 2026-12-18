//! AI realms' Stewards. A realm's first Town Centers start with a Steward (the start kit, like
//! its villagers); every other one is trained and paid for like a person's (#1976). An AI
//! realm's office has no villager cap and ignores fog (`realm_knows_map`).
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};

impl GameWorld {
    /// The match start kit of every AI realm: a Steward beside each Town Center it holds, walked
    /// in at once. Later Town Centers get theirs the way a person's do: the realm trains and
    /// pays for it. Called once when a match is built, never on a loaded game.
    pub fn seat_start_stewards(&mut self) {
        let seats: Vec<PlayerId> = self.diplomacy.conquests.ai_seats.iter().copied().collect();
        for player in seats {
            let towns: Vec<(EntityId, TileRect)> = self
                .player_buildings_of(player, BuildingKind::TownCenter)
                .filter(|b| b.is_complete() && b.hp > 0 && !self.steward_reserved(b, None))
                .map(|b| (b.id, b.footprint))
                .collect();
            // A match laid from a stage list already holds its Stewards: only the Town Centers
            // they do not cover get one.
            let present = self
                .units()
                .filter(|u| u.player == player && u.kind == UnitKind::Steward)
                .count();
            for (town, footprint) in towns.into_iter().skip(present) {
                if let Some(steward) = self.stand_up_steward(player, footprint) {
                    let _ = self.issue_garrison(player, steward, town);
                }
            }
        }
    }

    /// An AI realm's economy is not held back by fog: the AI's villagers went where they chose,
    /// and its Stewards own the land they can walk to, explored or not.
    pub(crate) fn realm_knows_map(&self, player: PlayerId) -> bool {
        self.diplomacy.conquests.ai_seats.contains(&player)
    }

    /// A new Steward on the first free tile around the Town Center.
    fn stand_up_steward(&mut self, player: PlayerId, footprint: TileRect) -> Option<EntityId> {
        let ring = (footprint.min.x - 1..=footprint.max.x)
            .map(|x| TileCoord::new(x, footprint.max.y))
            .chain(
                (footprint.min.x - 1..=footprint.max.x)
                    .map(|x| TileCoord::new(x, footprint.min.y - 1)),
            )
            .chain(
                (footprint.min.y..footprint.max.y).map(|y| TileCoord::new(footprint.min.x - 1, y)),
            )
            .chain((footprint.min.y..footprint.max.y).map(|y| TileCoord::new(footprint.max.x, y)));
        for tile in ring {
            if !self.tile_free(tile) {
                continue;
            }
            let Ok(at) = WorldPosition::from_tile_center(tile) else {
                continue;
            };
            if let Ok(id) = self.spawn_kind(player, UnitKind::Steward, at) {
                return Some(id);
            }
        }
        None
    }
}
