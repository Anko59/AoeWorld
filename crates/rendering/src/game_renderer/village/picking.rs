use super::*;

pub(super) fn fraction(value: f64, lo: f64, hi: f64) -> f64 {
    if hi <= lo {
        0.5
    } else {
        (value - lo) / (hi - lo)
    }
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
