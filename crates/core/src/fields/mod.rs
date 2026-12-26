//! Where farms stand around the building their food is brought to: the one rule
//! of the Stewards and of a player who holds Shift over a Mill or Town Center.
use crate::{TileCoord, TileRect};

/// The furthest a farm's middle may be from the ring round its drop-off, squared.
pub const FIELD_DELIVERY_SQUARED: u64 = 36;
/// The grid of `field_slot` round a drop-off of up to two farms a side: 4 by 4.
const RING: usize = 16;

/// Squared distance from `tile` to the closest tile of the ring around `rect`.
pub fn ring_distance(rect: TileRect, tile: TileCoord) -> u64 {
    let ring = TileCoord::new(
        tile.x.clamp(rect.min.x - 1, rect.max.x),
        tile.y.clamp(rect.min.y - 1, rect.max.y),
    );
    let dx = i64::from(tile.x) - i64::from(ring.x);
    let dy = i64::from(tile.y) - i64::from(ring.y);
    (dx * dx + dy * dy) as u64
}

/// Farm-sized cells needed to cover `extent` tiles: the ceiling of extent / pitch.
pub fn ring_cells(extent: i32, pitch: i32) -> i32 {
    (extent + pitch - 1) / pitch
}

/// How far the farm grid starts before a drop-off of `extent` tiles, so that
/// the ring stands evenly round it. A grid that starts at the building's corner
/// leaves the far corner fields of a Mill out of the delivery distance.
pub fn ring_margin(extent: i32, pitch: i32) -> i32 {
    (ring_cells(extent, pitch) * pitch - extent) / 2
}

/// The first tile of the farm in `slot` of the regular ring round `depot`.
/// Farms of `size` tile it at their own pitch; none where the depot stands.
pub fn field_slot(depot: TileRect, size: [i32; 2], slot: usize) -> Option<TileCoord> {
    let [width, depth] = size;
    let columns = ring_cells(depot.width(), width) + 2;
    let rows = ring_cells(depot.height(), depth) + 2;
    let slot = slot as i32;
    let (x, y) = (slot % columns, slot / columns);
    if y >= rows || (x > 0 && x < columns - 1 && y > 0 && y < rows - 1) {
        return None;
    }
    Some(TileCoord::new(
        depot.min.x - ring_margin(depot.width(), width) + (x - 1) * width,
        depot.min.y - ring_margin(depot.height(), depth) + (y - 1) * depth,
    ))
}

/// Every first tile a farm of `size` may have that still delivers to `depot`,
/// and some beyond: `field_distance` tells.
pub fn field_corners(depot: TileRect, size: [i32; 2]) -> TileRect {
    let range = FIELD_DELIVERY_SQUARED.isqrt() as i32 + 1;
    TileRect::from_xywh(
        depot.min.x - range - size[0] / 2,
        depot.min.y - range - size[1] / 2,
        depot.width() + 2 * range,
        depot.height() + 2 * range,
    )
}

/// The way from a farm at `corner` to `depot`, or none when it is too far.
pub fn field_distance(depot: TileRect, size: [i32; 2], corner: TileCoord) -> Option<u64> {
    let middle = TileCoord::new(corner.x + size[0] / 2, corner.y + size[1] / 2);
    let distance = ring_distance(depot, middle);
    (distance <= FIELD_DELIVERY_SQUARED).then_some(distance)
}

/// All places of a farm round `depot`, best first: the regular ring, which
/// wastes no ground, then the gaps beside it. Nearest first in both.
pub fn field_places(depot: TileRect, size: [i32; 2]) -> Vec<TileCoord> {
    let slots = (0..RING).filter_map(|slot| field_slot(depot, size, slot));
    let corners = field_corners(depot, size);
    let gaps = (corners.min.y..corners.max.y)
        .flat_map(|y| (corners.min.x..corners.max.x).map(move |x| TileCoord::new(x, y)));
    let mut places = nearest_first(depot, size, slots);
    places.extend(nearest_first(depot, size, gaps));
    places
}

fn nearest_first(
    depot: TileRect,
    size: [i32; 2],
    places: impl Iterator<Item = TileCoord>,
) -> Vec<TileCoord> {
    let mut ranked: Vec<_> = places
        .filter_map(|at| Some((field_distance(depot, size, at)?, at.y, at.x)))
        .collect();
    ranked.sort_unstable();
    let ranked = ranked.into_iter();
    ranked.map(|(_, y, x)| TileCoord::new(x, y)).collect()
}

#[cfg(test)]
mod tests;
