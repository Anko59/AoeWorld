//! Whether an unwatched attack-move group is in contact (#1524 W1, Task 3 of
//! #1780): a living enemy unit, or an enemy building tile, within its
//! members' sight plus what both sides can close before the group looks
//! again. Only then does it steer instead of riding. Chunks with no enemy at
//! all are passed on the chunk census; the units of the others are read, and
//! building tiles by 8-tile cell.
//!
//! A riding attack-move group looks again on its next placement turn, and on
//! any enemy entering the chunks it watches (`doze::doze_riders`), which cover
//! the same ground. A plain-move group reads no enemy: a hit, an order or a
//! view wakes it, so it watches only the chunks its members stand in.
use super::super::combat::look_chunks;
use super::group_ride::GROUP_RIDE_TICKS;
use super::*;
use crate::game_world::combat::office::CLASH_TILES;
use crate::game_world::unit_index::presence::PRESENCE_CELL_TILES;

/// The sight assumed for a member whose own sight is unknown.
const DEFAULT_SIGHT: i32 = 8;

/// Tiles past contact a steering group must be before it rides again.
const RELEASE_TILES: i32 = 10;

/// How far an enemy building can hit beyond its footprint (a castle with its
/// research, a bombard tower): the group wakes before the first arrow.
pub(super) const BUILDING_REACH_TILES: i32 = 14;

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
        let margin = self.contact_margin(group);
        TileRect::from_xywh(
            bounds.min.x - margin,
            bounds.min.y - margin,
            bounds.width() + 2 * margin,
            bounds.height() + 2 * margin,
        )
    }

    /// Whether the contact area reaches past the clash box, so a refusal for
    /// a building means no enemy unit stands within a clash search's reach.
    pub(super) fn contact_covers_clash(&self, group: &Group) -> bool {
        self.contact_margin(group) >= CLASH_TILES
    }

    /// Tiles the contact area extends beyond the group's bounds.
    pub(crate) fn contact_margin(&self, group: &Group) -> i32 {
        self.contact_margin_over(group, GROUP_RIDE_TICKS)
    }

    /// Tiles of ground round a column that must hold no enemy for it to walk
    /// a coarse turn. A march through enemy fortifications is exposed to fire,
    /// including a plain move that will not attack back. An attack-move group
    /// with an enemy within a fight's reach steers every tick, as a watched
    /// group does, so a fight is decided the same either way. Measured on the
    /// parity fight: at 10 tiles the unwatched archers end 0.2 apart from the
    /// watched ones, at 40 they match.
    pub(super) fn column_contact_margin(&self, group: &Group) -> i32 {
        const PLAIN_TILES: i32 = 10;
        const FIGHT_TILES: i32 = 40;
        if group.attack_move {
            FIGHT_TILES.max(self.contact_margin_over(group, self.formations.column_turn))
        } else {
            PLAIN_TILES
        }
    }

    /// `contact_margin` for a group that looks again after `turn` reference
    /// ticks. A column turn is longer than a ride turn, so it reaches further.
    pub(super) fn contact_margin_over(&self, group: &Group, turn: u64) -> i32 {
        if group.attack_move {
            // An enemy may reach it before its next look: both paces over one
            // turn, plus two tiles of margin (a wake, not a refusal).
            let ticks = u128::from(self.config.ticks(turn));
            let (num, den) = group.pace;
            // Closing speed: the group's own pace plus an enemy's, taken as up
            // to twice the group's (cavalry against marching infantry).
            const CLOSING_PACES: u128 = 3;
            let closing =
                (ticks * u128::from(num) * CLOSING_PACES / u128::from(den.max(1)) / 1024) as i32;
            // A group already steering in contact rides again only ten tiles
            // further out, so it does not flip between riding and steering.
            let release = if group.in_contact { RELEASE_TILES } else { 0 };
            self.group_sight(group) + closing + 2 + release
        } else {
            // A plain move reads no enemy; its members' own chunks carry the
            // view wake.
            0
        }
    }

    /// The widest sight among `group`'s members, in tiles.
    fn group_sight(&self, group: &Group) -> i32 {
        let mut last = None;
        let mut widest = None;
        for member in &group.members {
            let Some(&i) = self.lookup.get(&member.id) else {
                continue;
            };
            let unit = &self.units[i].state;
            let key = (unit.player, unit.kind, unit.holds_relic);
            if last == Some(key) {
                continue;
            }
            if let Some((_, _, los)) = self.unit_observer(unit) {
                last = Some(key);
                widest = widest.max(Some(i32::from(los)));
            }
        }
        widest.unwrap_or(DEFAULT_SIGHT)
    }

    /// The first enemy of `player` in `area`: a living unit not on a deck,
    /// then a building tile (by 8-tile cell).
    pub(super) fn contact_in(&self, area: TileRect, player: PlayerId) -> Option<Contact> {
        for chunk in look_chunks(area, SPATIAL_CHUNK_TILES) {
            if !self.enemies_present(&self.chunks.presence, chunk, player) {
                continue;
            }
            for &id in self.chunks.get(&chunk).into_iter().flatten() {
                if self.lookup.bucket_owner(id) == player {
                    continue;
                }
                let Some(&index) = self.lookup.get(&id) else {
                    continue;
                };
                let unit = &self.units[index].state;
                if unit.hp > 0
                    && area.contains(unit.position.tile_floor())
                    && self.is_enemy(player, unit.player)
                    && !self.embarked(id)
                    && !self.spy_hidden(id)
                {
                    return Some(Contact::Unit);
                }
            }
        }
        // Buildings hit from further than units are met: widen their ground by
        // their reach.
        let area = TileRect::from_xywh(
            area.min.x - BUILDING_REACH_TILES,
            area.min.y - BUILDING_REACH_TILES,
            area.width() + 2 * BUILDING_REACH_TILES,
            area.height() + 2 * BUILDING_REACH_TILES,
        );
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
