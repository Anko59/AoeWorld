//! One DAT composition path for resource bodies, trees and their depletion stages.
use super::*;
/// DE tree unit per map tree family code (`aoe_map::ResourceVisualFamily`);
/// generic, fish and unknown codes draw the oak.
const TREE_UNITS: [i32; 23] = [
    349,  // generic
    349,  // broadleaf: FOAK
    350,  // conifer: FPIN
    1053, // dry scrub: BUSH2
    351,  // tropical: FPAL
    349,  // shore fish (not a tree)
    349,  // deep fish (not a tree)
    2731, // spruce: SPRUCE
    413,  // snow pine: FSNO
    2732, // snow spruce: SPRUCESNOW
    1717, // birch: BIRCH
    1248, // autumn oak: FAUTUM
    1249, // snow oak: FAUTUMS
    2567, // green oak: GREENOAK
    1347, // cypress: CYPRESS
    1349, // olive: OLIVE
    1348, // italian pine: ITPINE
    1063, // acacia: FACA
    1052, // baobab: FBAO
    414,  // jungle: FJUN
    348,  // bamboo: FBAM
    1250, // dead tree: FDEAD
    1051, // dragon tree: FDRA
];

/// DE scenery unit per map decoration family code (`aoe_map::DecorationFamily`);
/// stone and cliff codes are drawn by their own kinds.
const PLANT_UNITS: [i32; 17] = [
    1362, // shrub: Plant Shrub Green
    1358, // grass: Grass Green
    -1,   // stone
    -1,   // cliff
    1359, // dry grass: Grass Dry
    1366, // flowers: Plant (Flower)
    1364, // weed: Plant Weed Green
    1360, // bush: Plant Bush Green
    2743, // heather: Plant Heather
    1175, // fern: GRSSP3 fern patch
    1351, // jungle plant: PLANT JUNGLE
    1354, // rainforest plant: PLANT RAINFOREST
    1353, // underbrush: PLANT UNDERBRUSH
    1352, // jungle underbrush: PLANT UNDERBRUSH JUNGLE
    709,  // cactus: FCAC
    1365, // dead plant: Plant Dead
    1091, // bones: SKELA animal skeleton
];

/// The DE mountains, in the order of their pieces.
const MOUNTAIN_UNITS: [i32; 11] = [310, 311, 744, 745, 1041, 1042, 1043, 1044, 1045, 1046, 1047];
/// Their sizes in a group: the summit, its shoulders and the hill at its foot.
const MOUNTAIN_SIZES: [f32; 4] = [1.0, 0.78, 0.56, 0.56];
/// The snowy ones, in the blue white of the snow ground. Their art has a rim
/// of dry grass, which this turns into snow as well.
const SNOWY_PIECES: std::ops::RangeInclusive<u8> = 8..=10;
const SNOW_LIGHT: [f32; 4] = [0.80, 0.89, 1.0, 1.0];
/// The snow-capped ones stand on grey rock ground; their rim is as yellow.
const CAPPED_PIECES: std::ops::RangeInclusive<u8> = 5..=7;
const ROCK_LIGHT: [f32; 4] = [0.82, 0.84, 0.95, 1.0];
const ROCK_UNIT: i32 = 623;
/// Rocks with snow on them, for a pile on snowy ground.
const SNOW_ROCK_UNIT: i32 = 2734;

/// Map decoration families (after `aoe_map::DecorationFamily`) whose sprites
/// stand tall enough to y-sort with units: shrubs, bushes and
/// cacti. Every other plant family is flat ground cover.
const TALL_PLANT_FAMILIES: [u8; 3] = [0, 7, 14];

/// Every DE unit this module can draw for map trees and plants.
pub fn scenery_units() -> impl Iterator<Item = i32> {
    TREE_UNITS
        .into_iter()
        .chain(PLANT_UNITS)
        .chain(MOUNTAIN_UNITS)
        .chain([ROCK_UNIT, SNOW_ROCK_UNIT])
        .filter(|&id| id >= 0)
}

pub(super) fn identity(r: SceneResource) -> Option<(i32, Option<u8>)> {
    let tree = TREE_UNITS
        .get(usize::from(r.visual_family))
        .copied()
        .unwrap_or(349);
    Some(match r.kind {
        0 => (
            match r.visual_family {
                5 => 69,
                6 => 455 + i32::from(r.visual_variant % 5),
                _ => 59,
            },
            None,
        ),
        1 => (tree, None),
        2 => (66, None),
        3 => (102, None),
        SceneResource::CHOPPED_TREE => (tree, Some(0)),
        SceneResource::TREE_STUMP => (415, None),
        SceneResource::ROCK if r.visual_family == SceneResource::SNOWY => (SNOW_ROCK_UNIT, None),
        SceneResource::ROCK => (ROCK_UNIT, None),
        SceneResource::MOUNTAIN => (
            MOUNTAIN_UNITS.get(usize::from(r.visual_variant)).copied()?,
            None,
        ),
        SceneResource::PLANT => (
            PLANT_UNITS
                .get(usize::from(r.visual_family))
                .copied()
                .filter(|&id| id >= 0)?,
            None,
        ),
        _ => return None,
    })
}
pub(in crate::game_renderer) fn present(art: &GameArt, r: SceneResource) -> bool {
    identity(r).is_some_and(|(id, _)| art.environment.get(id).is_some())
}
#[inline(never)]
pub(in crate::game_renderer) fn frames(
    art: &GameArt,
    r: SceneResource,
    animation: usize,
    emit: &mut dyn FnMut(GameFrame),
) {
    frames_select(art, r, animation, &mut |frame, _, _, _| frame, emit);
}

#[inline(never)]
pub(in crate::game_renderer) fn frames_select(
    art: &GameArt,
    r: SceneResource,
    animation: usize,
    select: &mut dyn FnMut(GameFrame, &[GameFrame], usize, usize) -> GameFrame,
    emit: &mut dyn FnMut(GameFrame),
) {
    let Some((id, state)) = identity(r) else {
        return;
    };
    let Some(c) = art.environment.get(id) else {
        return;
    };
    let parts = if let Some(state) = state {
        c.states
            .iter()
            .find(|(s, _)| *s == state)
            .map_or(&[][..], |(_, p)| p)
    } else {
        &c.parts
    };
    for p in parts {
        let mut f = p.frame;
        let (mut selected, mut stride) = (0, 1);
        if !p.animation.is_empty() {
            let angles = usize::from(p.angles).max(1);
            let count = p.animation.len() / angles;
            let row = usize::from(r.visual_variant) % angles;
            let phase = if p.frame_rate > 0.0 {
                let step = f64::from(p.frame_rate) * 1000.0;
                let period = step * count as f64 + f64::from(p.replay_delay) * 1000.0;
                let clock = (animation as f64 + aoe_core::loop_offset(r.id, period)) % period;
                ((clock / step) as usize).min(count - 1)
            } else {
                usize::from(r.visual_variant) % count
            };
            selected = row * count + phase;
            stride = count;
            f = p.animation[selected];
        }
        f = select(
            f,
            if p.frame_rate > 0.0 {
                &p.animation
            } else {
                &[]
            },
            selected,
            stride,
        );
        f.anchor = [0, 1].map(|i| f.anchor[i] - p.offset[i]);
        if matches!(
            r.kind,
            1 | SceneResource::CHOPPED_TREE | SceneResource::TREE_STUMP
        ) {
            f = tree_frame(f, r);
        }
        emit(f);
    }
}
// Move the art inside the resource tile. All parts, including the native
// shadow and the later stump, use one displacement in 96 x 48 source pixels.
// Apply it before culling and picking so the trunk and alpha mask agree.
fn tree_frame(frame: GameFrame, r: SceneResource) -> GameFrame {
    let [x, y] = r.position.map(|p| p.floor() as i32 as u32);
    let mut seed = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b);
    seed = (seed ^ (seed >> 16)).wrapping_mul(0x7feb_352d);
    seed ^= seed >> 15;
    let offset = |bits: u32| ((bits & 255) as f32 - 127.5) / 512.0;
    let (a, b) = (offset(seed), offset(seed >> 8));
    let mut f = scaled(frame, 0.96 + 0.52 * offset(seed >> 16));
    f.anchor[0] -= 48.0 * (a - b);
    f.anchor[1] -= 24.0 * (a + b);
    f
}

pub(super) fn primary(art: &GameArt, r: SceneResource, animation: usize) -> Option<GameFrame> {
    let mut first = None;
    frames(art, r, animation, &mut |f| {
        if first.is_none() {
            first = Some(f);
        }
    });
    first
}
pub(super) fn displayed_frames(
    art: &GameArt,
    r: SceneResource,
    animation: usize,
    emit: &mut dyn FnMut(GameFrame),
) {
    frames_select(
        art,
        r,
        animation,
        &mut |frame, frames, index, stride| {
            let resolved = if frames.is_empty() {
                art.resident_frame(frame)
            } else {
                art.resident_animation(frames, index, stride)
            };
            resolved.unwrap_or(frame)
        },
        emit,
    );
}

pub(super) fn emit(
    art: &GameArt,
    r: SceneResource,
    camera: SceneCamera,
    animation: usize,
    out: &mut dyn FnMut((Sprite, GameFrame, f64, u64)),
) {
    displayed_frames(art, r, animation, &mut |native| {
        let logical = world_frame(native);
        if resource_sprite_bounds(r, native, camera).is_none() {
            return;
        }
        let Some(mut frame) = art.resident_frame(native) else {
            return;
        };
        frame = world_frame(frame);
        let mountain = r.kind == SceneResource::MOUNTAIN;
        let mirrored = mountain && r.visual_family & 4 != 0;
        if mountain {
            frame = scaled(frame, MOUNTAIN_SIZES[usize::from(r.visual_family & 3)]);
        }
        if mirrored {
            frame.anchor[0] = frame.size[0] - frame.anchor[0];
        }
        if let Some(mut sprite) = scene_sprite(frame, r.position, r.elevation_meters, camera) {
            if mirrored {
                sprite.uv[0] += sprite.uv[2];
                sprite.uv[2] = -sprite.uv[2];
            }
            if mountain && SNOWY_PIECES.contains(&r.visual_variant) {
                sprite.color = SNOW_LIGHT;
            } else if mountain && CAPPED_PIECES.contains(&r.visual_variant) {
                sprite.color = ROCK_LIGHT;
            }
            if r.kind <= SceneResource::CHOPPED_TREE
                && !(r.kind == 0 && matches!(r.visual_family, 5 | 6))
            {
                sprite.pages[3] |= Sprite::OCCLUDER;
            }
            sprite.pages[3] |= u32::from(r.highlight & 3) << 4;
            let depth = object_depth(WorldObject::Resource(r, logical, None));
            let plane = Plane::at(r.position, r.elevation_meters, camera);
            let entry = (sprite, scaled(frame, camera.zoom as f32), depth, r.id);
            plane.native_shadow(art, false, entry, out);
            if lies_flat(r) {
                plane.lay(entry, out);
            } else if mountain {
                // Rising ground in front must not cut its foot off.
                plane.footprint(entry, out);
            } else {
                out(entry);
            }
        }
    });
}

pub(super) fn lies_flat(r: SceneResource) -> bool {
    // Flat ground decor (grass, flowers, mossy patches, bones) lies on the
    // ground plane below every unit and building, whatever its depth: it
    // must never cover a body walking over it. Only tall bushes y-sort.
    r.kind == SceneResource::PLANT && !TALL_PLANT_FAMILIES.contains(&r.visual_family)
        || matches!(
            r.kind,
            SceneResource::CHOPPED_TREE | SceneResource::TREE_STUMP
        )
}

pub(super) fn animation_frame(
    art: &GameArt,
    r: SceneResource,
    animation: usize,
    camera: SceneCamera,
) -> Option<usize> {
    let mut key = None;
    frames(art, r, animation, &mut |f| {
        if resource_sprite_bounds(r, f, camera).is_some() {
            key = Some(
                key.unwrap_or(0_usize)
                    .wrapping_mul(31)
                    .wrapping_add(f.stream as usize),
            );
        }
    });
    key
}
