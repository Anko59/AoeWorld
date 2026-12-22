//! The 8-tile cells that mirror every unit, for the animals' and the
//! fighters' looks at who stands near.
use super::{cell_of, unit_key};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};

/// A live unit mirrored into the wildlife cell grid, so animals can find
/// nearby units through point lookups instead of scanning the population.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CellUnit {
    pub(in crate::game_world) id: EntityId,
    pub(in crate::game_world) position: WorldPosition,
    pub(in crate::game_world) player: PlayerId,
    pub(in crate::game_world) kind: UnitKind,
    pub(super) alive: bool,
}

#[derive(Debug, Default)]
pub(super) struct CellUnits {
    pub(super) units: Vec<CellUnit>,
    pub(super) dead: usize,
    /// One owner present here and how many of the bodies are theirs: a cell
    /// of one player alone is passed over by that player's looks unread.
    owner: PlayerId,
    owned: usize,
}

impl CellUnits {
    pub(super) fn push(&mut self, unit: CellUnit) {
        if self.units.is_empty() {
            (self.owner, self.owned) = (unit.player, 0);
        }
        self.owned += usize::from(unit.player == self.owner);
        self.units.push(unit);
    }

    pub(super) fn swap_remove(&mut self, slot: usize) -> CellUnit {
        let gone = self.units.swap_remove(slot);
        self.owned -= usize::from(gone.player == self.owner);
        if self.owned == 0
            && let Some(first) = self.units.first().map(|u| u.player)
        {
            self.owner = first;
            self.owned = self.units.iter().filter(|u| u.player == first).count();
        }
        gone
    }

    fn holds_only(&self, player: PlayerId) -> bool {
        self.owner == player && self.owned == self.units.len()
    }
}

impl GameWorld {
    /// Calls `f` with every living body of a player hostile to `viewer` on
    /// the tiles of `area`, cell by cell.
    pub(in crate::game_world) fn each_enemy_body(
        &self,
        viewer: PlayerId,
        area: TileRect,
        mut f: impl FnMut(&CellUnit),
    ) {
        if area.max.x <= area.min.x || area.max.y <= area.min.y {
            return;
        }
        let first = cell_of(area.min);
        let last = cell_of(TileCoord::new(area.max.x - 1, area.max.y - 1));
        for y in first.1..=last.1 {
            for x in first.0..=last.0 {
                let Some(cell) = self.wildlife.unit_cells.get(&unit_key((x, y))) else {
                    continue;
                };
                if cell.holds_only(viewer) {
                    continue;
                }
                for unit in &cell.units {
                    if unit.player != viewer
                        && unit.alive
                        && area.contains(unit.position.tile_floor())
                        && self.is_enemy(viewer, unit.player)
                    {
                        f(unit);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(id: u32, player: u16) -> CellUnit {
        CellUnit {
            id: EntityId(id),
            position: WorldPosition::default(),
            player: PlayerId(player),
            kind: UnitKind::Villager,
            alive: true,
        }
    }

    #[test]
    fn a_cell_knows_when_one_player_is_alone_in_it() {
        let mut cell = CellUnits::default();
        let alone = |cell: &CellUnits| [1, 2].map(|p| cell.holds_only(PlayerId(p)));
        cell.push(body(1, 1));
        cell.push(body(2, 1));
        assert_eq!(alone(&cell), [true, false]);
        cell.push(body(3, 2));
        assert_eq!(alone(&cell), [false, false]);
        // The first owner leaves: the cell follows who is left.
        cell.swap_remove(0);
        assert_eq!(alone(&cell), [false, false]);
        cell.swap_remove(1);
        assert_eq!(alone(&cell), [false, true]);
        cell.push(body(4, 1));
        assert_eq!(alone(&cell), [false, false]);
        // Emptied and taken by another player.
        cell.swap_remove(0);
        cell.swap_remove(0);
        cell.push(body(5, 2));
        assert_eq!(alone(&cell), [false, true]);
    }
}
