/// Elevation can move a sprite vertically, never horizontally. Skip the
/// terrain contact query only beyond the most generous horizontal reach.
pub(crate) fn visible_height(
    camera: aoe_core::Camera,
    position: [f64; 2],
    extent: [f64; 2],
    query: impl FnOnce() -> f32,
) -> Option<f32> {
    let point = camera.world_to_screen(position);
    if !certain(camera, point, extent) {
        return Some(query());
    }
    if !within(point.x, camera.viewport[0], extent[0] * camera.zoom) {
        return None;
    }
    let height = query();
    visible(camera, position, f64::from(height), extent).then_some(height)
}

fn certain(camera: aoe_core::Camera, point: aoe_core::ScreenPoint, extent: [f64; 2]) -> bool {
    camera.zoom > 0.0
        && camera.viewport.iter().all(|v| v.is_finite() && *v > 0.0)
        && [point.x, point.y, extent[0], extent[1], camera.zoom]
            .iter()
            .all(|v| v.is_finite())
}

fn within(value: f64, size: f64, reach: f64) -> bool {
    value >= -reach && value <= size + reach
}

/// Reject only origins outside every possible body/shadow bound.
pub(crate) fn visible(
    camera: aoe_core::Camera,
    position: [f64; 2],
    height: f64,
    extent: [f64; 2],
) -> bool {
    let point = camera.world_to_screen_at_height(position, height);
    !certain(camera, point, extent)
        || (within(point.x, camera.viewport[0], extent[0] * camera.zoom)
            && within(point.y, camera.viewport[1], extent[1] * camera.zoom))
}

#[cfg(test)]
#[path = "tests/culling.rs"]
mod tests;
