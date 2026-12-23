//! Screen bounds used to reject terrain chunks outside the camera.
use super::*;
pub(super) fn projected_chunk_intersects(
    camera: Camera,
    min: [i32; 2],
    max: [i32; 2],
    bounds: (i16, i16),
    margin_tiles: f64,
) -> bool {
    let margin = margin_tiles * aoe_core::ISO_TILE_WIDTH * camera.zoom;
    chunk_overlaps_horizontal(camera, min, max, margin)
        && chunk_overlaps_vertical(camera, min, max, bounds, margin)
}

pub(super) fn chunk_overlaps_horizontal(
    camera: Camera,
    min: [i32; 2],
    max: [i32; 2],
    margin: f64,
) -> bool {
    let [x0, y0] = min.map(f64::from);
    let [x1, y1] = max.map(f64::from);
    camera.world_to_screen([x1, y0]).x >= -margin
        && camera.world_to_screen([x0, y1]).x <= camera.viewport[0] + margin
}

pub(super) fn chunk_overlaps_vertical(
    camera: Camera,
    min: [i32; 2],
    max: [i32; 2],
    (low, high): (i16, i16),
    margin: f64,
) -> bool {
    camera
        .world_to_screen_at_height(max.map(f64::from), f64::from(low))
        .y
        >= -margin
        && camera
            .world_to_screen_at_height(min.map(f64::from), f64::from(high))
            .y
            <= camera.viewport[1] + margin
}

pub(super) fn projected_subscription(
    camera: Camera,
    config: aoe_core::WorldConfig,
    whole: TileRect,
    probes: &std::collections::BTreeMap<(i32, i32), (i16, i16)>,
) -> TileRect {
    if whole.width().max(whole.height()) > 160 || probes.is_empty() {
        return whole;
    }
    // Height only shifts the vertical projection. The opposite corners
    // of the enclosing square can never be on screen at any height, so
    // the terrain loader need not fetch a probe for them.
    let margin = 8.0 * aoe_core::ISO_TILE_WIDTH * camera.zoom;
    let mut lo = whole.max;
    let mut hi = whole.min;
    for y in whole.min.y.div_euclid(CHUNK_TILES)..=(whole.max.y - 1).div_euclid(CHUNK_TILES) {
        for x in whole.min.x.div_euclid(CHUNK_TILES)..=(whole.max.x - 1).div_euclid(CHUNK_TILES) {
            let min = [x * CHUNK_TILES, y * CHUNK_TILES];
            let max = min.map(|v| v + CHUNK_TILES);
            if !chunk_overlaps_horizontal(camera, min, max, margin) {
                continue;
            }
            let at = probes.get(&(x, y)).map_or(whole, |&bounds| {
                visible_tiles_for_height_bounds(
                    camera,
                    config,
                    camera.focus_elevation_meters,
                    Some(bounds),
                )
            });
            let left = at.min.x.max(x * CHUNK_TILES).max(whole.min.x);
            let top = at.min.y.max(y * CHUNK_TILES).max(whole.min.y);
            let right = at.max.x.min((x + 1) * CHUNK_TILES).min(whole.max.x);
            let bottom = at.max.y.min((y + 1) * CHUNK_TILES).min(whole.max.y);
            if left < right && top < bottom {
                lo.x = lo.x.min(left);
                lo.y = lo.y.min(top);
                hi.x = hi.x.max(right);
                hi.y = hi.y.max(bottom);
            }
        }
    }
    if lo.x < hi.x && lo.y < hi.y {
        TileRect::new(lo, hi)
    } else {
        whole
    }
}
