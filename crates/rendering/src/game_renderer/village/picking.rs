use super::*;

/// Use the visible phase's geometry, retaining the requested rectangle
/// only when no phase in this row is resident.
pub fn scene_unit_pick_bounds(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    animation: usize,
) -> Option<[f64; 4]> {
    actor_bounds(art, unit, camera, animation, true)
        .or_else(|| scene_unit_bounds(art, unit, camera, animation))
}

pub(super) fn fraction(value: f64, lo: f64, hi: f64) -> f64 {
    if hi <= lo {
        0.5
    } else {
        (value - lo) / (hi - lo)
    }
}

/// Pixel-accurate unit hit for a point already inside the sprite rectangle:
/// the drawn frame's texel at that point must be opaque. Units whose frame
/// has no mask keep the rectangle hit.
pub fn scene_unit_alpha_hit(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    animation: usize,
    point: aoe_core::ScreenPoint,
) -> bool {
    let Some((bounds, frame, mirrored)) = actor_frame_bounds(art, unit, camera, animation, true)
    else {
        return true;
    };
    art.pick_alpha_hit(
        frame,
        fraction(point.x, bounds[0], bounds[2]),
        fraction(point.y, bounds[1], bounds[3]),
        mirrored,
    )
}

/// Resolve the hull and alpha mask together from the displayed body.
pub fn scene_resource_pick(
    art: &GameArt,
    resource: SceneResource,
    camera: SceneCamera,
    animation: usize,
    point: aoe_core::ScreenPoint,
) -> Option<([f64; 4], bool)> {
    let frame = if environment::present(art, resource) {
        let mut first = None;
        environment::displayed_frames(art, resource, animation, &mut |frame| {
            first.get_or_insert(frame);
        });
        first?
    } else {
        let (frame, _) = resource_presentation_at(art, resource, animation)?;
        scenery::resident(art, resource, frame).unwrap_or(frame)
    };
    let bounds = resource_sprite_bounds(resource, frame, camera)?;
    // The hull includes a trunk-base box below the sprite.
    let outside =
        point.x < bounds[0] || point.x > bounds[2] || point.y < bounds[1] || point.y > bounds[3];
    let opaque = outside
        || art.pick_alpha_hit(
            frame,
            fraction(point.x, bounds[0], bounds[2]),
            fraction(point.y, bounds[1], bounds[3]),
            false,
        );
    Some((bounds, opaque))
}
