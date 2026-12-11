//! Whether an unwatched group is in contact (#1524 W1): a living enemy unit,
//! or an enemy building tile, within its members' sight plus what both sides
//! can close before the group looks again. Only then does it steer instead
//! of riding. Chunks with no enemy at all are passed on the chunk census;
//! the units of the others are read, and building tiles by 8-tile cell.
//!
//! A riding group looks again on its next placement turn, and on any enemy
//! entering the chunks it watches (`doze::doze_riders`), which cover the same
//! ground: an enemy beyond that ground reaches the group's sight only by
//! crossing into a watched chunk first.
use super::super::combat::look_chunks;
use super::*;
use crate::game_world::unit_index::presence::PRESENCE_CELL_TILES;

/// Tiles a rider and an enemy can close between two looks of a riding group
/// (`group_ride::GROUP_RIDE_TICKS`, 0.8 s: under 2 tiles each at cavalry
/// pace), and room for an army to form up before it meets one: at 6 the
/// unwatched fight of `parity_3` lost 6% more siege hit points than watched.
const CLOSING_TILES: i32 = 10;
/// The sight assumed for a member whose own sight is unknown.
const DEFAULT_SIGHT: i32 = 8;

/// What a group ran into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Contact {
    Unit,
    Building,
}

impl GameWorld {
    /// The ground round `bounds` (tiles a group's members stand on or land
    /// on) that must hold no enemy for the group to ride: its widest sight
    /// plus `CLOSING_TILES`.
    pub(super) fn contact_area(&self, group: &Group, bounds: TileRect) -> TileRect {
        let margin = if group.attack_move {
            // An enemy may reach it before its next look: both paces over one
            // ride turn, plus two tiles of margin (a wake, not a refusal).
            let ticks = u128::from(self.config.ticks(super::group_ride::GROUP_RIDE_TICKS));
            let (num, den) = group.pace;
            // Closing speed: the group's own pace plus an enemy's, taken as up
            // to twice the group's (cavalry against marching infantry).
            const CLOSING_PACES: u128 = 3;
            let closing =
                (ticks * u128::from(num) * CLOSING_PACES / u128::from(den.max(1)) / 1024) as i32;
            self.group_sight(group) + closing + 2
        } else {
            self.group_sight(group) + CLOSING_TILES
        };
        TileRect::from_xywh(
            bounds.min.x - margin,
            bounds.min.y - margin,
            bounds.width() + 2 * margin,
            bounds.height() + 2 * margin,
        )
    }

    /// The widest sight among `group`'s members, in tiles.
    fn group_sight(&self, group: &Group) -> i32 {
        group
            .members
            .iter()
            .filter_map(|m| self.lookup.get(&m.id))
            .filter_map(|&index| self.unit_observer(&self.units[index].state))
            .map(|(_, _, los)| i32::from(los))
            .max()
            .unwrap_or(DEFAULT_SIGHT)
    }

    /// The first enemy of `player` in `area`: a living unit not on a deck,
    /// then a building tile (by 8-tile cell).
    pub(super) fn contact_in(&self, area: TileRect, player: PlayerId) -> Option<Contact> {
        for chunk in look_chunks(area, SPATIAL_CHUNK_TILES) {
            if !self.enemies_present(&self.chunks.presence, chunk, player) {
                continue;
            }
            for &id in self.chunks.get(&chunk).into_iter().flatten() {
                let Some(&index) = self.lookup.get(&id) else {
                    continue;
                };
                let unit = &self.units[index].state;
                if unit.hp > 0
                    && area.contains(unit.position.tile_floor())
                    && self.is_enemy(player, unit.player)
                    && !self.embarked(id)
                {
                    return Some(Contact::Unit);
                }
            }
        }
        let buildings = look_chunks(area, SPATIAL_CHUNK_TILES)
            .any(|chunk| self.enemies_present(&self.vision.building_chunks, chunk, player))
            && look_chunks(area, PRESENCE_CELL_TILES).any(|cell| {
                self.vision
                    .building_cells
                    .players(cell)
                    .any(|owner| self.is_enemy(player, owner))
            });
        buildings.then_some(Contact::Building)
    }
}
