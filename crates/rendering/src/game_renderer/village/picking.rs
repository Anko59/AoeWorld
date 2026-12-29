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

/// Requested part rectangles while the building has no presented body.
pub fn scene_building_hit(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    animation: usize,
    point: aoe_core::ScreenPoint,
) -> bool {
    if unit.kind.is_imported() {
        if !unit.kind.imported_building() || unit.visual.is_roof_flag() {
            return false;
        }
        if village::frames(art, unit).is_some() {
            return scene_unit_bounds(art, unit, camera, animation).is_some_and(
                |[left, top, right, bottom]| {
                    point.x >= left && point.x <= right && point.y >= top && point.y <= bottom
                },
            );
        }
    }
    let ndc = [
        point.x / camera.viewport[0] * 2.0 - 1.0,
        1.0 - point.y / camera.viewport[1] * 2.0,
    ];
    let mut hit = false;
    village::building(art, unit, camera, animation, &mut |(sprite, _, _, _)| {
        let [x, y] = std::array::from_fn(|i| {
            (ndc[i] - f64::from(sprite.position[i])) / f64::from(sprite.radius[i])
        });
        hit |= slant::local(slant::skew(&sprite), 0.5 + x * 0.5, 0.5 - y * 0.5)
            .into_iter()
            .all(|v| (0.0..=1.0).contains(&v));
    });
    hit
}
