//! A small, exhaustive query on the live eight-tile spatial mirror.
use super::{GameWorld, cell_of, unit_key};
use aoe_core::{PlayerId, TileCoord, TileRect};

impl GameWorld {
    /// Occupants at the threshold keep it open regardless of owner.
    /// Unlike spacing, check even the last occupant of a dense cell.
    pub(in crate::game_world) fn gate_wanted_open(
        &self,
        query: TileRect,
        rect: TileRect,
        owner: Option<PlayerId>,
    ) -> bool {
        let start = cell_of(query.min);
        let end = cell_of(TileCoord::new(query.max.x - 1, query.max.y - 1));
        for y in start.1..=end.1 {
            for x in start.0..=end.0 {
                let Some(cell) = self.wildlife.unit_cells.get(&unit_key((x, y))) else {
                    continue;
                };
                for entry in &cell.units {
                    if !entry.alive {
                        continue;
                    }
                    let tile = entry.position.tile_floor();
                    if query.contains(tile)
                        && (Some(entry.player) == owner || rect.contains(tile))
                        && !self.embarked(entry.id)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
}
