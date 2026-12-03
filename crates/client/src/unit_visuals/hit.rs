/// Native anchors may lie below the image; their small ground target is usable.
pub(crate) fn actor_hit(bounds: [f64; 4], foot: [f64; 2], point: [f64; 2], zoom: f64) -> bool {
    let dx = point[0] - foot[0];
    let dy = point[1] - foot[1];
    (point[0] >= bounds[0]
        && point[0] <= bounds[2]
        && point[1] >= bounds[1]
        && point[1] <= bounds[3])
        || dx * dx + dy * dy <= (5.0 * zoom).powi(2)
}

/// Sprite-body hits need no ground query. A horizontal miss of both the body
/// and the small ground target cannot be repaired by any terrain height.
pub(crate) fn actor_hit_projected(
    bounds: Option<[f64; 4]>,
    foot_x: f64,
    point: [f64; 2],
    zoom: f64,
    project: impl FnOnce() -> [f64; 2],
) -> bool {
    if bounds.is_some_and(|b| {
        point[0] >= b[0] && point[0] <= b[2] && point[1] >= b[1] && point[1] <= b[3]
    }) {
        return true;
    }
    let dx = point[0] - foot_x;
    let fallback_x =
        bounds.is_none() && point[0] >= foot_x - 7.0 * zoom && point[0] <= foot_x + 7.0 * zoom;
    if !fallback_x && dx * dx > (5.0 * zoom).powi(2) {
        return false;
    }
    let foot = project();
    let bounds = bounds.unwrap_or([
        foot[0] - 7.0 * zoom,
        foot[1] - 30.0 * zoom,
        foot[0] + 7.0 * zoom,
        foot[1] + 2.0 * zoom,
    ]);
    actor_hit(bounds, foot, point, zoom)
}

/// A resource's tight hull: the ellipse inscribed in its sprite rectangle,
/// shrunk a little, plus a trunk-base box around the foot (the anchor, which
/// may lie at or below the sprite's bottom edge). Crowns and ore piles are
/// blobs, so the rectangle's empty corners stay clickable ground, but the
/// base of a tree is where players click.
pub(crate) fn resource_hull_hit(bounds: [f64; 4], foot: [f64; 2], point: [f64; 2]) -> bool {
    const SCALE: f64 = 0.85;
    let (width, height) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
    let (a, b) = (width / 2.0 * SCALE, height / 2.0 * SCALE);
    if a <= 0.0 || b <= 0.0 {
        return false;
    }
    let dx = (point[0] - (bounds[0] + bounds[2]) / 2.0) / a;
    let dy = (point[1] - (bounds[1] + bounds[3]) / 2.0) / b;
    let base = (point[0] - foot[0]).abs() <= (width * 0.25).max(6.0)
        && (-height * 0.15..=height * 0.05 + 6.0).contains(&(point[1] - foot[1]));
    dx * dx + dy * dy <= 1.0 || base
}

/// Whether a resource under the pointer yields to what stands there. A
/// gatherer in the selection may work through the scenery that is in front of a
/// building, so only a nearer building takes the click (and `actor`, which the
/// caller limits to attack or hunt targets for a gatherer). Anything else rarely
/// wants a tree: every unit or building under the pointer wins over it.
pub(crate) fn resource_hidden(
    gatherer: bool,
    actor: bool,
    building_depth: Option<f64>,
    resource_depth: f64,
) -> bool {
    if gatherer {
        actor || building_depth.is_some_and(|depth| depth > resource_depth)
    } else {
        actor || building_depth.is_some()
    }
}
