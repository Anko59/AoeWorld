//! AI realms' free economic office (#1524 W3; rule decided 2026-12-08). Every finished Town
//! Center of an AI seat holds a Steward from the Dark Age on, at no cost, and its domain takes
//! every villager it can reach: no Castle Age, no price, no 100-villager cap. Human players keep
//! the Steward rules (Castle Age, the price, 100 villagers a Steward).
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};

/// Ticks between two seatings: five game seconds at 10 Hz, staggered by player.
pub(crate) const SEAT_EVERY: u64 = 50;

impl GameWorld {
    /// Seat a Steward in every finished Town Center of every AI realm that has none: an idle
    /// Steward of the realm walks in first, else a new one stands up beside the Town Center.
    /// Each realm's turn comes once every `SEAT_EVERY` ticks.
    pub(crate) fn seat_realm_offices(&mut self) {
        let tick = self.tick().0;
        let players: Vec<PlayerId> = self
            .diplomacy
            .conquests
            .ai_seats
            .iter()
            .copied()
            .filter(|p| (tick + u64::from(p.0)).is_multiple_of(SEAT_EVERY))
            .collect();
        for player in players {
            let towns: Vec<(EntityId, TileRect)> = self
                .player_buildings_of(player, BuildingKind::TownCenter)
                .filter(|b| b.is_complete() && b.hp > 0 && !self.steward_reserved(b, None))
                .map(|b| (b.id, b.footprint))
                .collect();
            'towns: for (town, footprint) in towns {
                // A stranded Steward can be first in the roster for every town.
                // Only a refused walk rules out the candidate. A full garrison
                // or an accepted reservation must not create another Steward.
                for id in self.idle_realm_stewards(player) {
                    match self.issue_garrison(player, id, town) {
                        Err(crate::EconomyError::Movement(crate::GameWorldError::Unreachable)) => {
                            continue;
                        }
                        _ => continue 'towns,
                    }
                }
                if let Some(local) = self.stand_up_steward(player, footprint) {
                    let _ = self.issue_garrison(player, local, town);
                }
            }
            for home in self.economy.steward_homes.values_mut() {
                if home.player == player {
                    home.realm_office = true;
                }
            }
        }
    }

    /// An AI realm's economy is not held back by fog: the AI's villagers went where they chose,
    /// and its Stewards own the land they can walk to, explored or not.
    pub(crate) fn realm_knows_map(&self, player: PlayerId) -> bool {
        self.diplomacy.conquests.ai_seats.contains(&player)
    }

    /// Idle candidates in identifier order, excluding those already promised to a town.
    fn idle_realm_stewards(&self, player: PlayerId) -> Vec<EntityId> {
        let walking: Vec<EntityId> = self.economy.garrison_stewards.values().copied().collect();
        self.economy
            .steward_homes
            .values()
            .filter(|home| home.player == player && home.town_center.is_none())
            .map(|home| home.id)
            .filter(|id| !walking.contains(id))
            .filter(|id| {
                self.unit(*id).is_some_and(|u| {
                    u.hp > 0 && u.kind == UnitKind::Steward && !u.moving && !self.embarked(*id)
                })
            })
            .collect()
    }

    /// A new Steward on the first free tile around the Town Center, at no cost.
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
