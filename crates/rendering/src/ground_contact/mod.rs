//! Flat-ground clearance follows the displayed frame below its native hotspot.
/// Depth along the isometric view ray through a world contact. At any one
/// pixel, projected Y fixes `x + y - height`, so `x + y` increases toward
/// the camera for terrain and sprites alike. Height is already in projection.
pub fn depth([x, y]: [f64; 2]) -> f64 {
    x + y
}

/// One world-depth unit spans half a tile vertically. Preserve the ordinary
/// offset until the frame reaches farther below its hotspot; one pixel of
/// slack keeps its last raster row ahead of coplanar ground on every backend.
pub(crate) fn frame_clearance(minimum: f64, height: f32, anchor: f32) -> f64 {
    minimum.max((f64::from(height - anchor) + 1.0) / (aoe_core::ISO_TILE_HEIGHT / 2.0))
}

#[cfg(test)]
mod tests;
