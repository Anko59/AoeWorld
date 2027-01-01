use super::*;

/// Visibility from the same selected frames, native hotspots and zoomed bounds
/// used by drawing, including the missing-art marker.
pub fn scene_building_visible(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    animation: usize,
) -> bool {
    if unit.kind.imported_building() && village::frames(art, unit).is_some() {
        return scene_unit_bounds(art, unit, camera, animation).is_some();
    }
    let mut visible = false;
    village::building(art, unit, camera, animation, &mut |_| visible = true);
    visible
}

/// Screen-space roof line of the native parts currently emitted for a building.
pub fn scene_building_top(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    animation: usize,
) -> Option<f64> {
    if unit.kind.imported_building() && village::frames(art, unit).is_some() {
        return actor_bounds(art, unit, camera, animation, true).map(|bounds| bounds[1]);
    }
    let mut top = None::<f64>;
    village::resident_building(
        art,
        unit,
        camera,
        animation,
        &mut |(sprite, _, _, _), _, _| {
            let y =
                (1.0 - f64::from(sprite.position[1] + sprite.radius[1])) * camera.viewport[1] / 2.0;
            top = Some(top.map_or(y, |old| old.min(y)));
        },
    );
    top
}

#[path = "picking.rs"]
mod picking;
pub use picking::{scene_building_hit, scene_resource_pick};

/// The requested native body rectangle, available before the cell streams in.
pub fn scene_unit_bounds(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    animation: usize,
) -> Option<[f64; 4]> {
    actor_bounds(art, unit, camera, animation, false)
}

fn actor_bounds(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    animation: usize,
    use_resident_cell: bool,
) -> Option<[f64; 4]> {
    if unit.kind.building_side().is_some() {
        return None;
    }
    let (mut frame, mirrored) = actor_frame(art, unit, animation, use_resident_cell)?;
    if mirrored {
        frame.anchor[0] = frame.size[0] - frame.anchor[0];
    }
    let (zoom, _) = unit.visual.sprite_style(camera.zoom);
    if zoom != camera.zoom && camera.zoom > 0.0 {
        frame = scaled(frame, (zoom / camera.zoom) as f32);
    }
    sprite_screen_bounds(
        lifted(frame, unit),
        unit.position,
        f64::from(unit.elevation_meters),
        camera,
    )
}

fn actor_frame(
    art: &GameArt,
    unit: SceneUnit,
    animation: usize,
    use_resident_cell: bool,
) -> Option<(GameFrame, bool)> {
    let (frames, stride, animated) = village::frames(art, unit)?;
    let phase = if unit.kind.actor_slot().is_some() {
        usize::from(unit.actor_frame() >> if unit.kind.native_directions() { 4 } else { 3 })
            .min(stride - 1)
    } else if animated {
        animation % stride
    } else {
        0
    };
    let (index, mirrored) = unit_frame_index(unit, stride, phase, frames.len() / stride);
    let frame = world_frame(if use_resident_cell {
        actor_frames::resident_frame(art, unit, frames, index, stride)?
    } else {
        *frames.get(index)?
    });
    Some((frame, mirrored))
}

/// Keep native flags over the roof, including lower side turrets. Raise
/// ground-level flag sets to the top of the same art that draws the building.
pub fn scene_roof_flag(art: &GameArt, building: SceneUnit, mut flag: SceneUnit) -> SceneUnit {
    let lift = actor_frame(art, building, 0, false)
        .zip(actor_frame(art, flag, 0, false))
        .map_or(0.0, |((roof, _), (pole, _))| {
            let pole_below_top = roof.anchor[1] + pole.size[1] - pole.anchor[1];
            if pole_below_top <= roof.size[1] / 3.0 {
                0.0
            } else {
                pole_below_top
            }
        });
    flag.visual = flag.visual.with_roof_lift(lift);
    flag
}

fn lifted(mut frame: GameFrame, unit: SceneUnit) -> GameFrame {
    frame.anchor[1] += unit.visual.roof_lift().unwrap_or_default() as f32;
    frame
}

/// Exclude packed actor phases that cannot affect visible animated pixels.
pub fn scene_unit_render_key(art: &GameArt, mut unit: SceneUnit, camera: SceneCamera) -> SceneUnit {
    if unit.kind.actor_slot().is_some()
        && !village::frames(art, unit).is_some_and(|(frames, stride, _)| {
            stride > 1 && frames_visible(frames, stride, unit, camera)
        })
    {
        unit.facing &= if unit.kind.native_directions() { 15 } else { 7 };
        unit.visual = unit.visual.with_damage_stage(0);
    }
    unit
}

pub(super) fn frames_visible(
    frames: &[GameFrame],
    stride: usize,
    unit: SceneUnit,
    camera: SceneCamera,
) -> bool {
    let (direction, flipped) = unit_direction(unit, frames.len() / stride);
    frames[direction * stride..(direction + 1) * stride]
        .iter()
        .any(|frame| {
            let mut frame = world_frame(*frame);
            if flipped {
                frame.anchor[0] = frame.size[0] - frame.anchor[0];
            }
            sprite_screen_bounds(
                lifted(frame, unit),
                unit.position,
                f64::from(unit.elevation_meters),
                camera,
            )
            .is_some()
        })
}

/// Shared minimum depth above the ground. Native actor frames that extend
/// farther below their hotspot receive additional clearance at emission.
/// Ordinary frames retain their relative ordering.
const GROUND_CLEARANCE: f64 = 1.5;
const DECK_CLEARANCE: f64 = 1.25;

const FOOTPRINT_MARGIN: f64 = 0.01;

pub(in crate::game_renderer) fn building_half_extent(
    unit: SceneUnit,
    art: Option<&crate::BuildingArt>,
) -> [f64; 2] {
    if let Some(art) = art {
        let [x, y] = art.footprint.map(|value| f64::from(value) / 2.0);
        if matches!(art.unit_id, 792 | 796) {
            [y, x]
        } else {
            [x, y]
        }
    } else {
        match unit.kind.oriented_building_id(unit.facing) {
            Some(796) => [2.0, 0.5],
            Some(792) => [0.5, 2.0],
            _ => [unit.kind.building_side().unwrap_or(1.0) / 2.0; 2],
        }
    }
}

pub(super) fn bridge_deck(unit: SceneUnit) -> bool {
    unit.kind
        .building_slot()
        .is_some_and(|slot| (65..=70).contains(&slot))
}

pub(super) fn footprint_depth(position: [f64; 2], elevation: f64, half: [f64; 2]) -> f64 {
    crate::ground_contact::depth([position[0] + half[0], position[1] + half[1]], elevation)
        + FOOTPRINT_MARGIN
}

pub(super) fn building_sprite_depth(unit: SceneUnit) -> Option<f64> {
    let half = unit.visual.building_half_size()?;
    Some(footprint_depth(
        unit.position,
        f64::from(unit.elevation_meters),
        half,
    ))
}

pub(super) fn building_depth(unit: SceneUnit, art: Option<&crate::BuildingArt>) -> f64 {
    let elevation = f64::from(unit.elevation_meters);
    if unit.visual.ghost() {
        crate::ground_contact::depth(unit.position, elevation) + 32.0
    } else if bridge_deck(unit) {
        // Picking compares this with the terrain; the deck is drawn as ground.
        crate::ground_contact::depth(unit.position, elevation) + DECK_CLEARANCE
    } else {
        footprint_depth(unit.position, elevation, building_half_extent(unit, art))
    }
}

// Project the measured DE 623 ground rim onto the native 96×48 tile diamond.
const ROCK_HALF_EXTENT: [f64; 2] = [100.0 / 96.0, 86.0 / 96.0];
/// The tiles a mountain blocks around its own, the summit of a group and the
/// smaller ones beside it.
const MOUNTAIN_HALF_EXTENTS: [[f64; 2]; 2] = [[2.5; 2], [1.5; 2]];

/// Ground covered by scenery that stands wider than its tile.
pub(super) fn scenery_half_extent(r: SceneResource) -> Option<[f64; 2]> {
    match r.kind {
        SceneResource::ROCK => Some(ROCK_HALF_EXTENT),
        SceneResource::MOUNTAIN => {
            Some(MOUNTAIN_HALF_EXTENTS[usize::from(r.visual_family & 3 != 0)])
        }
        _ => None,
    }
}

/// Static body depth used by hit testing before comparing against terrain.
pub fn scene_unit_depth(art: &GameArt, unit: SceneUnit) -> f64 {
    if let Some(depth) = building_sprite_depth(unit) {
        return depth;
    }
    if unit.kind.building_side().is_some() {
        let id = unit.kind.oriented_building_id(unit.facing);
        return building_depth(
            unit,
            art.compositions.iter().find(|b| Some(b.unit_id) == id),
        );
    }
    object_depth(WorldObject::Unit(unit))
}

pub(super) fn object_depth(object: WorldObject) -> f64 {
    let position = object.position();
    let clearance = match object {
        // Order feedback stays above a building used as the rally target.
        WorldObject::Resource(r, _, _) if r.kind == SceneResource::RALLY_FLAG => 4.0,
        WorldObject::Resource(r, _, _) if let Some(half) = scenery_half_extent(r) => {
            // The near bank of a summit can rise two levels above its
            // anchor. Keep the whole mountain group in front of that bank
            // without moving its contact or changing the order of its pieces.
            let rise = if r.kind == SceneResource::MOUNTAIN {
                2.0
            } else {
                0.0
            };
            return footprint_depth(position, r.elevation_meters + rise, half);
        }
        WorldObject::Unit(unit) if unit.kind.building_side().is_some() => {
            return building_depth(unit, None);
        }
        _ => GROUND_CLEARANCE,
    };
    crate::ground_contact::depth(position, object.elevation_meters()) + clearance
}

pub(super) fn animates(art: &GameArt, unit: SceneUnit, camera: SceneCamera) -> bool {
    if let Some(slot @ (4 | 40)) = unit.kind.building_slot()
        && !art
            .compositions
            .iter()
            .any(|b| Some(b.unit_id) == unit.kind.building_id() && !b.parts.is_empty())
    {
        let frames = &art.buildings[usize::from(slot)];
        return (slot == 40 || frames.len() == 44)
            && frames.iter().any(|f| {
                sprite_screen_bounds(
                    world_frame(*f),
                    unit.position,
                    f64::from(unit.elevation_meters),
                    camera,
                )
                .is_some()
            });
    }
    if unit.visual.moving() && unit.kind.building_side().is_some() {
        return art
            .compositions
            .iter()
            .find(|b| Some(b.unit_id) == unit.kind.oriented_building_id(unit.facing))
            .is_some_and(|b| {
                let elapsed = art.building_elapsed(unit.id.0);
                elapsed < f64::from(b.destruction_millis())
                    && b.states.iter().any(|(role, parts)| {
                        *role == 0
                            && parts
                                .iter()
                                .any(|p| p.frame_rate > 0.0 && p.animation.len() > 1)
                    })
                    && scene_building_visible(art, unit, camera, 0)
            });
    }
    if unit.kind.is_foundation() {
        return false;
    }
    if unit.kind.building_id().is_some() {
        return art
            .compositions
            .iter()
            .find(|b| Some(b.unit_id) == unit.kind.oriented_building_id(unit.facing))
            .is_some_and(|b| {
                // A healthy wall draws frame 0 of each part; only damage animates.
                let wall = matches!(
                    unit.kind,
                    SceneUnitKind::PalisadeWall | SceneUnitKind::StoneWall
                );
                let parts: &[_] = if wall { &[] } else { &b.parts };
                let damage = usize::from(unit.visual.damage_stage())
                    .checked_sub(1)
                    .and_then(|i| b.damage.get(i))
                    .into_iter()
                    .flat_map(|d| &d.parts);
                parts.iter().chain(damage).any(|p| {
                    p.frame_rate > 0.0
                        && p.animation.len() > 1
                        && scene_sprite(
                            world_frame(p.frame),
                            unit.position,
                            f64::from(unit.elevation_meters),
                            camera,
                        )
                        .is_some()
                })
            });
    }
    let Some((frames, stride, true)) = village::frames(art, unit) else {
        return false;
    };
    frames_visible(frames, stride, unit, camera)
}

pub(in crate::game_renderer) fn resource_sprite_bounds(
    resource: SceneResource,
    frame: GameFrame,
    camera: SceneCamera,
) -> Option<[f64; 4]> {
    sprite_screen_bounds(
        world_frame(frame),
        resource.position,
        resource.elevation_meters,
        camera,
    )
}

pub(super) fn sprite_screen_bounds(
    frame: GameFrame,
    position: [f64; 2],
    elevation_meters: f64,
    camera: SceneCamera,
) -> Option<[f64; 4]> {
    if camera.viewport[0] <= 0.0 || camera.viewport[1] <= 0.0 {
        return None;
    }
    let projection = Camera {
        center: camera.center,
        zoom: camera.zoom,
        viewport: camera.viewport,
        focus_elevation_meters: camera.focus_elevation_meters,
    };
    let screen = projection.world_to_screen_at_height(position, elevation_meters);
    let width = f64::from(frame.size[0]) * camera.zoom;
    let height = f64::from(frame.size[1]) * camera.zoom;
    let left = screen.x - f64::from(frame.anchor[0]) * camera.zoom;
    let top = screen.y - f64::from(frame.anchor[1]) * camera.zoom;
    let right = left + width;
    let bottom = top + height;
    if right < 0.0 || bottom < 0.0 || left > camera.viewport[0] || top > camera.viewport[1] {
        return None;
    }
    Some([left, top, right, bottom])
}
