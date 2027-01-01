use super::*;
use crate::resource_frame_index;
use crate::terrain::diagnostic_terrain_frames;

#[path = "village/environment.rs"]
pub(super) mod environment;
#[path = "village/fish.rs"]
mod fish;
#[path = "scenery.rs"]
mod scenery;
#[path = "village/mod.rs"]
mod village;
pub use fish::scene_resource_animation_frame;

#[path = "village/bounds.rs"]
pub(super) mod bounds;
#[path = "village/fronts.rs"]
mod fronts;
#[path = "world_sprites/object.rs"]
mod object;
use object::WorldObject;
#[path = "world_sprites/presented.rs"]
pub(crate) mod presented;
use presented::PresentedPicks;
#[path = "village/ground_art.rs"]
pub(super) mod ground_art;
pub(super) use bounds::resource_sprite_bounds;
use bounds::{object_depth, sprite_screen_bounds};
use ground_art::{Plane, alpha_shadow};
#[path = "village/actors.rs"]
mod actor_frames;
pub use actor_frames::actor_frame_index;
use actor_frames::{unit_direction, unit_frame_index};
pub use bounds::{
    scene_building_hit, scene_building_top, scene_building_visible, scene_resource_pick,
    scene_roof_flag, scene_unit_bounds, scene_unit_depth, scene_unit_render_key,
};

/// Fallback broadleaf selection retains its paired shadow index.
fn scene_resource_index(resource: SceneResource, count: usize) -> Option<usize> {
    if resource.kind == 1 && resource.visual_family != 0 && count >= 14 {
        // The broadleaf table's first eleven entries are the reviewed healthy set.
        resource_frame_index(1, resource.visual_variant % 11, count)
    } else {
        resource_frame_index(resource.kind, resource.visual_variant, count)
    }
}

pub fn scene_resource_presentation(
    art: &GameArt,
    resource: SceneResource,
) -> Option<(GameFrame, Option<GameFrame>)> {
    resource_presentation_at(art, resource, 0)
}

pub(super) fn resource_presentation_at(
    art: &GameArt,
    resource: SceneResource,
    animation: usize,
) -> Option<(GameFrame, Option<GameFrame>)> {
    if environment::present(art, resource) {
        return environment::primary(art, resource, animation).map(|f| (f, None));
    }
    if resource.kind == 0 && matches!(resource.visual_family, 5 | 6) {
        return fish::frame(art, resource, animation).map(|f| (f, None));
    }
    if resource.kind >= SceneResource::CLIFF
        || matches!(
            resource.kind,
            SceneResource::CHOPPED_TREE | SceneResource::TREE_STUMP
        )
    {
        return scenery::frame(art, resource).map(|frame| (frame, None));
    }
    if resource.kind == 1 {
        let family = match resource.visual_family {
            2 => Some((&art.tree_families[0], 9, &[1_u8, 2, 3, 4, 7, 8][..])),
            4 => Some((
                &art.tree_families[1],
                13,
                &[0_u8, 1, 2, 3, 5, 6, 8, 10, 11, 12][..],
            )),
            _ => None,
        };
        // A missing or incomplete reviewed group falls back to broadleaf art.
        if let Some((frames, expected, approved)) = family {
            if frames.len() == expected {
                let index = approved[usize::from(resource.visual_variant) % approved.len()];
                return frames
                    .get(usize::from(index))
                    .copied()
                    .map(|frame| (frame, None));
            }
        }
    }
    let frames = art.resources.get(usize::from(resource.kind))?;
    let index = scene_resource_index(resource, frames.len())?;
    Some((
        *frames.get(index)?,
        if resource.kind == 1 {
            art.tree_shadows.get(index).copied()
        } else {
            None
        },
    ))
}

pub fn scene_resource_frame(art: &GameArt, resource: SceneResource) -> Option<GameFrame> {
    scene_resource_presentation(art, resource).map(|(frame, _)| frame)
}

#[path = "village/residency.rs"]
mod residency;
pub use residency::{
    scene_native_frames, scene_native_prefetch, scene_native_substitutes,
    scene_resource_native_frames,
};

#[cfg(test)]
pub(super) use presented::world_sprite_frames;

// Keep the shared object pass out of the large backend packet builders.
#[inline(never)]
pub(super) fn emit_world_sprite_frames(
    art: &GameArt,
    terrain: SceneGround<'_>,
    resources: &[SceneResource],
    units: &[SceneUnit],
    camera: SceneCamera,
    animation: usize,
    picks: &mut PresentedPicks,
    mut emit: impl FnMut((Sprite, GameFrame, f64, u64)),
) {
    #[cfg(feature = "frame-bench")]
    crate::frame_cost::add(
        crate::frame_cost::Counter::SpriteInputs,
        resources.len() + units.len(),
    );
    if terrain.is_empty() {
        for (sprite, frame) in diagnostic_terrain_frames(art, camera) {
            emit((sprite, frame, f64::NEG_INFINITY, 0));
        }
    }
    let projection = Camera {
        center: camera.center,
        zoom: camera.zoom,
        viewport: camera.viewport,
        focus_elevation_meters: camera.focus_elevation_meters,
    };
    let foundation_depths = super::ground::contacts::depths(units, terrain);
    let fronts = fronts::Fronts::new(art, units, resources, &foundation_depths);
    // Preserve resource-before-unit submission without allocating/copying an
    // unsorted intermediate object vector on every frame.
    for &r in resources.iter().filter(|&&r| environment::present(art, r)) {
        environment::emit(art, r, camera, animation, &mut emit);
    }
    let objects = resources
        .iter()
        .filter(|&&r| !environment::present(art, r))
        .filter_map(|resource| {
            let (frame, shadow) = resource_presentation_at(art, *resource, animation)?;
            let frame = scenery::resident(art, *resource, frame)?;
            let shadow = shadow
                .and_then(|frame| art.resident_frame(frame))
                .map(world_frame);
            Some(WorldObject::Resource(*resource, world_frame(frame), shadow))
        })
        .chain(units.iter().copied().map(WorldObject::Unit));

    picks.begin(units.len());
    let mut last_building = None;
    let mut indices = 0..;
    for object in objects {
        let WorldObject::Unit(unit) = object else {
            let WorldObject::Resource(resource, frame, paired_shadow) = object else {
                continue;
            };
            let depth = object_depth(object);
            if resource.kind == SceneResource::RALLY_FLAG && art.scenery.rally_flags.is_empty() {
                scenery::emit_flag(resource, camera, depth, &mut emit);
                continue;
            }
            let plane = Plane::at(resource.position, resource.elevation_meters, camera);
            if let Some(shadow_frame) = paired_shadow {
                if let Some(mut sprite) = scene_sprite(
                    shadow_frame,
                    resource.position,
                    resource.elevation_meters,
                    camera,
                ) {
                    sprite.pages[3] |= Sprite::CAST_SHADOW;
                    let shadow_frame = scaled(shadow_frame, camera.zoom as f32);
                    plane.lay((sprite, shadow_frame, depth, object.stable_id()), &mut emit);
                }
            } else if let Some((sprite, shadow_frame)) = alpha_shadow(
                frame,
                resource.position,
                resource.elevation_meters,
                camera,
                0.2,
            ) {
                plane.lay((sprite, shadow_frame, depth, object.stable_id()), &mut emit);
            }
            if let Some(mut sprite) =
                scene_sprite(frame, resource.position, resource.elevation_meters, camera)
            {
                if resource.kind <= SceneResource::CHOPPED_TREE
                    && !(resource.kind == 0 && matches!(resource.visual_family, 5 | 6))
                {
                    sprite.pages[3] |= Sprite::OCCLUDER;
                }
                sprite.pages[3] |= u32::from(resource.highlight & 3) << 4;
                let entry = (
                    sprite,
                    scaled(frame, camera.zoom as f32),
                    depth,
                    resource.id,
                );
                if environment::lies_flat(resource) {
                    plane.lay(entry, &mut emit);
                } else {
                    emit(entry);
                }
            }
            continue;
        };
        let unit_index = indices.next().unwrap();
        let ground =
            projection.world_to_screen_at_height(unit.position, f64::from(unit.elevation_meters));
        let above_foundation = |depth: f64| foundation_depths.raise(unit.id, depth);
        let plane = Plane::at(unit.position, f64::from(unit.elevation_meters), camera);
        // A finished deck and its walls are ground: over the water and the land,
        // under every unit, tree and building.
        let deck = bounds::bridge_deck(unit) && !unit.visual.ghost();
        if unit.kind.building_side().is_some() {
            let flat = deck || village::lies_flat(art, unit);
            let collapse = unit.visual.moving() && !flat && !unit.visual.ghost();
            village::resident_building(
                art,
                unit,
                camera,
                animation,
                &mut |(mut sprite, frame, depth, id), index, phase| {
                    if unit.visual.ghost() {
                        sprite = tint_ghost(sprite, unit);
                    } else if !unit.visual.moving()
                        && !unit.kind.rubble()
                        && !bounds::bridge_deck(unit)
                        && unit.kind.building_id().is_some_and(|id| id != 50)
                    {
                        sprite.pages[3] |= Sprite::OCCLUDER;
                    }
                    if let Some(frame) = art.resident_frame(frame) {
                        sprite.uv = frame.atlas.uv;
                        sprite.pages[0] = frame.atlas.page;
                        picks.record(art, unit_index, sprite, frame, camera, index, phase);
                        let entry = (sprite, frame, above_foundation(depth), id);
                        if !unit.visual.ghost() {
                            plane.native_shadow(art, deck, entry, &mut emit);
                        }
                        if deck {
                            plane.lay_deck(entry, &mut emit);
                        } else if flat {
                            plane.lay(entry, &mut emit);
                        } else if collapse {
                            plane.footprint(entry, &mut emit);
                        } else {
                            emit(entry);
                        }
                    }
                },
            );
            continue;
        }
        let corpse = unit.kind.is_corpse() || unit.kind.imported_corpse();
        // A collapse sorts like the building it replaces; its rubble and every
        // dead body lie on the ground.
        let collapse = unit.kind.imported_building() && unit.visual.moving();
        let flat = deck || corpse && !collapse && !unit.visual.ghost();
        let actor_depth = |depth| fronts.actor_depth(unit.position, depth);
        // Living actors and airborne effects read world depth in painter order.
        let screen_foot = (!corpse && (unit.visual.colour().is_some() || unit.visual.effect()))
            .then_some(ground.y as f32);
        let order = |sprite| {
            if let Some(y) = screen_foot {
                Sprite::with_painter_order(sprite, y)
            } else {
                sprite
            }
        };
        let roof_lift = unit.visual.roof_lift();
        let building_depth = if roof_lift.is_some() {
            last_building
                .filter(|&(id, _)| id == unit.id)
                .map(|(_, depth)| depth)
        } else {
            let depth = bounds::building_sprite_depth(unit).map(above_foundation);
            if let Some(depth) = depth {
                last_building = Some((unit.id, depth));
            }
            depth
        };
        let mut screen = ground;
        screen.y -= roof_lift.unwrap_or_default() * camera.zoom;
        let Some((frames, stride, animated)) = village::frames(art, unit) else {
            if roof_lift.is_some() {
                continue;
            }
            village::marker(unit, camera, &mut |(sprite, frame, depth, id)| {
                let depth = building_depth.unwrap_or_else(|| actor_depth(depth));
                let sprite = if unit.visual.ghost() {
                    tint_ghost(sprite, unit)
                } else {
                    order(sprite)
                };
                picks.record(art, unit_index, sprite, frame, camera, 0, 0);
                emit((sprite, frame, depth, id));
            });
            continue;
        };
        let Some((frame, flipped, index)) =
            actor_frames::drawn(art, unit, frames, stride, animated, animation)
        else {
            continue;
        };
        let (zoom, color) = unit.visual.sprite_style(camera.zoom);
        let scale = zoom as f32;
        let width = f64::from(frame.size[0]) * zoom;
        let height = f64::from(frame.size[1]) * zoom;
        if screen.x + width < 0.0
            || screen.y + height < 0.0
            || screen.x - width > camera.viewport[0]
            || screen.y - height > camera.viewport[1]
        {
            continue;
        }
        let mut uv = frame.atlas.uv;
        if flipped {
            uv[0] += uv[2];
            uv[2] = -uv[2];
        }
        let x = screen.x
            - if flipped {
                width - f64::from(frame.anchor[0]) * zoom
            } else {
                f64::from(frame.anchor[0]) * zoom
            };
        let y = screen.y - f64::from(frame.anchor[1]) * zoom;
        let mut sprite = Sprite {
            position: [
                ((x + width / 2.0) / camera.viewport[0] * 2.0 - 1.0) as f32,
                (1.0 - (y + height / 2.0) / camera.viewport[1] * 2.0) as f32,
            ],
            radius: [
                (width / camera.viewport[0]) as f32,
                (height / camera.viewport[1]) as f32,
            ],
            color,
            uv,
            depths: [0.0; 4],
            terrain_blend: [[0.0; 4]; 2],
            pages: [frame.atlas.page, 0, 0, 0],
        }
        .with_owner(unit.visual);
        sprite = order(sprite);
        if unit.visual.ghost() {
            sprite = tint_ghost(sprite, unit);
        } else if unit.kind.imported_building()
            && !unit.kind.imported_corpse()
            && roof_lift.is_none()
        {
            sprite.pages[3] |= Sprite::OCCLUDER;
        }
        if roof_lift.is_none() && !unit.visual.effect() {
            picks.record(
                art,
                unit_index,
                sprite,
                frame,
                camera,
                index,
                index % stride,
            );
        }
        let mut scaled_frame = frame;
        scaled_frame.size = scaled_frame.size.map(|value| value * scale);
        scaled_frame.anchor = scaled_frame.anchor.map(|value| value * scale);
        let depth = building_depth.unwrap_or_else(|| {
            let base =
                crate::ground_contact::depth(unit.position, f64::from(unit.elevation_meters));
            let clearance = crate::ground_contact::frame_clearance(
                object_depth(object) - base,
                frame.size[1],
                frame.anchor[1],
            );
            actor_depth(base + clearance)
        });
        let id = object.stable_id();
        let entry = (sprite, scaled_frame, depth, id);
        let casts_shadow = roof_lift.is_none() && !unit.visual.ghost() && !unit.visual.effect();
        if casts_shadow && frame.stream != 0 {
            plane.native_shadow(art, deck, entry, &mut emit);
        } else if casts_shadow
            && !corpse
            && let Some((shadow, shadow_frame)) = alpha_shadow(
                frame,
                unit.position,
                f64::from(unit.elevation_meters),
                camera,
                0.28,
            )
        {
            plane.lay((shadow, shadow_frame, depth, id), &mut emit);
        }
        if deck {
            plane.lay_deck(entry, &mut emit);
        } else if flat {
            plane.lay(entry, &mut emit);
        } else if collapse && building_depth.is_some() {
            plane.footprint(entry, &mut emit);
        } else {
            emit(entry);
        }
    }
}

fn tint_ghost(mut sprite: Sprite, unit: SceneUnit) -> Sprite {
    sprite.color = if unit.visual.invalid_ghost() {
        [3.0, 0.2, 0.2, 0.5]
    } else {
        [1.0, 1.0, 1.0, 0.5]
    };
    sprite.with_painter_order(f32::INFINITY)
}

/// Art frames are authored for the original 96 by 48 pixel tile diamond, so
/// they grow with the terrain to this world's `ISO_TILE_WIDTH`.
fn world_frame(frame: GameFrame) -> GameFrame {
    scaled(
        frame,
        aoe_core::ISO_TILE_WIDTH as f32 / crate::terrain::TERRAIN_NATIVE_DIAMOND_WIDTH,
    )
}

fn scene_sprite(
    frame: GameFrame,
    position: [f64; 2],
    elevation_meters: f64,
    camera: SceneCamera,
) -> Option<Sprite> {
    let bounds = sprite_screen_bounds(frame, position, elevation_meters, camera)?;
    let [left, top, right, bottom] = bounds;
    let width = right - left;
    let height = bottom - top;
    Some(Sprite {
        position: [
            ((left + width / 2.0) / camera.viewport[0] * 2.0 - 1.0) as f32,
            (1.0 - (top + height / 2.0) / camera.viewport[1] * 2.0) as f32,
        ],
        radius: [
            (width / camera.viewport[0]) as f32,
            (height / camera.viewport[1]) as f32,
        ],
        color: [1.0; 4],
        uv: frame.atlas.uv,
        depths: [0.0; 4],
        terrain_blend: [[0.0; 4]; 2],
        pages: [frame.atlas.page, 0, 0, 0],
    })
}

fn scaled(mut frame: GameFrame, scale: f32) -> GameFrame {
    frame.size = [frame.size[0] * scale, frame.size[1] * scale];
    frame.anchor = [frame.anchor[0] * scale, frame.anchor[1] * scale];
    frame
}

#[cfg(test)]
#[path = "village/tests/layer_order.rs"]
mod layer_order_tests;

pub(super) fn scene_unit_animates(art: &GameArt, unit: SceneUnit, camera: SceneCamera) -> bool {
    bounds::animates(art, unit, camera)
}
