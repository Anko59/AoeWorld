//! Points on the weapon perimeter and tiles on the line of approach.
use super::{FIXED_SUBUNITS_PER_TILE, WorldPosition};

/// Aim half a tile inside range to account for snapping to the tile centre.
pub(super) fn direct_firing_tile(
    from: WorldPosition,
    target: WorldPosition,
    distance: i64,
    range: i64,
) -> Option<WorldPosition> {
    let advance = (distance - range + i64::from(FIXED_SUBUNITS_PER_TILE / 2)).min(distance);
    tile_along_ray(from, target, distance, advance)
}

pub(super) fn tile_along_ray(
    from: WorldPosition,
    target: WorldPosition,
    distance: i64,
    advance: i64,
) -> Option<WorldPosition> {
    let along = |from: i32, to: i32| {
        let offset = (i64::from(to) - i64::from(from)) * advance / distance;
        (i64::from(from) + offset) as i32
    };
    let at = WorldPosition::new(along(from.x, target.x), along(from.y, target.y));
    WorldPosition::from_tile_center(at.tile_floor()).ok()
}

pub(in crate::game_world::combat) fn circle_positions(
    center: WorldPosition,
    radius: i32,
) -> Vec<WorldPosition> {
    const DIRECTIONS: [(i32, i32); 12] = [
        (1024, 0),
        (886, 512),
        (512, 886),
        (0, 1024),
        (-512, 886),
        (-886, 512),
        (-1024, 0),
        (-886, -512),
        (-512, -886),
        (0, -1024),
        (512, -886),
        (886, -512),
    ];
    DIRECTIONS
        .into_iter()
        .map(|(x, y)| {
            WorldPosition::new(center.x + x * radius / 1024, center.y + y * radius / 1024)
        })
        .collect()
}
