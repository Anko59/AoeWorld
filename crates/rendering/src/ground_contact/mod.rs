//! Flat-ground clearance follows the displayed frame below its native hotspot.
/// Depth along the camera axis through a world contact. The projection fixes
/// `x + y - height` on each ray. Moving one level nearer along that ray adds
/// three depth units, while moving down across level ground adds one per half
/// tile of screen travel. Sprite clearance uses the latter scale.
pub(crate) fn depth([x, y]: [f64; 2], height: f64) -> f64 {
    x + y + 2.0 * height
}

/// One world-depth unit spans half a tile vertically. Preserve the ordinary
/// offset until the frame reaches farther below its hotspot; one pixel of
/// slack keeps its last raster row ahead of coplanar ground on every backend.
pub(crate) fn frame_clearance(minimum: f64, height: f32, anchor: f32) -> f64 {
    minimum.max((f64::from(height - anchor) + 1.0) / (aoe_core::ISO_TILE_HEIGHT / 2.0))
}

#[cfg(test)]
mod tests;
