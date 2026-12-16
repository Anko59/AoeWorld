//! Whole upright scenery frames drawn through the shared world-object path.
use crate::game_renderer::SceneResource;
use crate::{GameArt, GameFrame};

pub(super) fn resident(
    art: &GameArt,
    resource: SceneResource,
    frame: GameFrame,
) -> Option<GameFrame> {
    if resource.kind == SceneResource::RALLY_FLAG && frame.stream != 0 {
        let frames = &art.scenery.rally_flags;
        return art.resident_animation(
            frames,
            usize::from(resource.visual_variant) % 10,
            frames.len(),
        );
    }
    art.resident_frame(frame)
}

/// A scenery piece selected from its approved source group.
pub(super) fn frame(art: &GameArt, resource: SceneResource) -> Option<GameFrame> {
    match resource.kind {
        SceneResource::RALLY_FLAG => art
            .scenery
            .rally_flags
            .get(usize::from(resource.visual_variant) % 10)
            .copied()
            .or_else(|| {
                art.scenery
                    .rally_flags
                    .is_empty()
                    .then(|| flag_frame([24.0, 40.0], [2.0, 40.0]))
            }),
        // Oak, pine and palm all reference graphic 1699 / SLP 1252 in the trial.
        SceneResource::CHOPPED_TREE => art
            .scenery
            .logs
            .get(usize::from(resource.visual_variant) % 2)
            .copied(),
        SceneResource::TREE_STUMP => art
            .scenery
            .stumps
            .get(usize::from(resource.visual_variant) % 3)
            .copied(),
        SceneResource::ROCK => rock(art, resource),
        SceneResource::PLANT => dressing(art, resource),
        _ => None,
    }
}

fn rock(art: &GameArt, resource: SceneResource) -> Option<GameFrame> {
    let rocks = &art.scenery.rocks;
    if rocks.len() != 7 {
        return None;
    }
    // Low loose rocks are distinct from the tall gatherable ore piles.
    const PILES: [usize; 3] = [0, 2, 4];
    Some(rocks[PILES[usize::from(resource.visual_variant) % PILES.len()]])
}

fn dressing(_art: &GameArt, _resource: SceneResource) -> Option<GameFrame> {
    // Plants draw only native DE art (environment compositions); the trial
    // pack's patches read as ore or stumps. Fallen-log dressing is gone:
    // log/stump art reads as a choppable tree, so only real depleted trees
    // (`CHOPPED_TREE`/`TREE_STUMP`) draw it.
    None
}

// Every atlas backend reserves this opaque texel, including the trial pack
// whose archives omit FLAGM. Keep the fallback in the shared sprite path.
fn flag_frame(size: [f32; 2], anchor: [f32; 2]) -> GameFrame {
    GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page: 2,
            uv: [
                0.0,
                0.0,
                1.0 / crate::GAME_ATLAS_SIDE as f32,
                1.0 / crate::GAME_ATLAS_SIDE as f32,
            ],
        },
        size,
        anchor,
    }
}

#[inline(never)]
pub(super) fn emit_flag(
    resource: SceneResource,
    camera: super::SceneCamera,
    depth: f64,
    emit: &mut impl FnMut((super::Sprite, GameFrame, f64, u64)),
) {
    for (frame, color) in [
        (flag_frame([3.0, 40.0], [2.0, 40.0]), [0.9, 0.85, 0.65, 1.0]),
        (
            flag_frame([21.0, 14.0], [-1.0, 39.0]),
            [0.25, 0.55, 1.0, 1.0],
        ),
    ] {
        if let Some(mut sprite) =
            super::scene_sprite(frame, resource.position, resource.elevation_meters, camera)
        {
            sprite.color = color;
            emit((
                sprite,
                super::scaled(frame, camera.zoom as f32),
                depth,
                resource.id,
            ));
        }
    }
}
