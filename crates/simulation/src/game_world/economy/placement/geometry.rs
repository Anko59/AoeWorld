//! Shared integer footprint geometry.
use crate::GameWorldError;
use aoe_core::{TileCoord, TileRect, WorldPosition};

pub(crate) fn position(tile: TileCoord) -> Result<WorldPosition, GameWorldError> {
    WorldPosition::from_tile_center(tile).map_err(|_| GameWorldError::InvalidPosition)
}
pub(crate) fn distance_squared(a: TileCoord, b: TileCoord) -> u64 {
    let x = u64::from(a.x.abs_diff(b.x));
    let y = u64::from(a.y.abs_diff(b.y));
    x.saturating_mul(x).saturating_add(y.saturating_mul(y))
}

/// The outermost tiles of a rectangle in row order, including each corner once.
pub(in super::super) fn border_tiles(rect: TileRect) -> impl Iterator<Item = TileCoord> {
    let across = (rect.width() - 1).max(1) as usize;
    (rect.min.y..rect.max.y).flat_map(move |y| {
        let edge = y == rect.min.y || y + 1 == rect.max.y;
        (rect.min.x..rect.max.x)
            .step_by(if edge { 1 } else { across })
            .map(move |x| TileCoord::new(x, y))
    })
}

/// The ring one tile outside the footprint. Door and street checks can
/// stop at the first answer without making a list.
pub(in super::super) fn perimeter_tiles(rect: TileRect) -> impl Iterator<Item = TileCoord> {
    border_tiles(TileRect::new(
        TileCoord::new(rect.min.x - 1, rect.min.y - 1),
        TileCoord::new(rect.max.x + 1, rect.max.y + 1),
    ))
}

pub(crate) fn perimeter(rect: TileRect) -> Vec<TileCoord> {
    perimeter_tiles(rect).collect()
}

/// Is `tile` in the one-tile ring around `rect`, corners included?
pub(crate) fn adjacent(rect: TileRect, tile: TileCoord) -> bool {
    tile.x >= rect.min.x - 1
        && tile.x <= rect.max.x
        && tile.y >= rect.min.y - 1
        && tile.y <= rect.max.y
        && !rect.contains(tile)
}

#[cfg(test)]
#[path = "../../tests/economy/buildings/geometry.rs"]
mod tests;
