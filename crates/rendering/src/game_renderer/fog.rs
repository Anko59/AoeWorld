//! Fog shares ground geometry and the 112-byte GPU packet. Its spare high
//! atlas-page byte carries three 2-bit vertex levels and a presence bit.
use super::*;

/// The light on the world. `version` changes whenever `at` may give another
/// light, so what was lit for the same version need not be lit again.
#[derive(Clone, Copy)]
pub struct SceneLight<'a> {
    pub version: u64,
    pub at: &'a dyn Fn([f64; 2]) -> f32,
}
impl SceneLight<'_> {
    pub(super) const FULL: Self = Self {
        version: 0,
        at: &|_| 1.0,
    };
}

/// The bits of `Sprite::pages[2]` that carry the fog of a ground packet.
pub(super) const PACKED: u32 = 0xff00_0000;
const LEVELS: [f32; 4] = [0.0, 0.45, 0.725, 1.0];

fn code(value: f32) -> u32 {
    if value == 1.0 {
        return 3;
    }
    if value == 0.0 {
        return 0;
    }
    LEVELS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - value).abs().total_cmp(&(*b - value).abs()))
        .map_or(3, |(i, _)| i as u32)
}

pub(super) fn vertices(
    triangle: &ProjectedSurfaceTriangle,
    light: &dyn Fn([f64; 2]) -> f32,
) -> [f32; 3] {
    triangle
        .points
        .map(|p| LEVELS[code(light([p.world[0], p.world[1]])) as usize])
}

pub(crate) fn surface_packet(packet: &mut Sprite, values: [f32; 3]) {
    pack(packet, values.map(code));
}

fn pack(packet: &mut Sprite, levels: [u32; 3]) {
    if levels != [3; 3] {
        let [a, b, c] = levels;
        packet.pages[2] |= (128 | a | b << 2 | c << 4) << 24;
    }
}

/// Neighbouring faces share corners. Keep their quantized light only for
/// this pass. Ground is painted diagonal by diagonal (`x + y`), and a face
/// spans at most three of them, so the slots hold four diagonals of up to 256
/// corners each. A collision costs one more lookup, never a wrong value.
pub(super) struct CornerLight([([f64; 2], u32); 1024]);

impl CornerLight {
    pub(super) fn new() -> Self {
        Self([([f64::NAN; 2], 0); 1024])
    }

    pub(super) fn shade(
        &mut self,
        packet: &mut Sprite,
        face: &ProjectedSurfaceTriangle,
        light: &dyn Fn([f64; 2]) -> f32,
    ) {
        let levels = face.points.map(|point| {
            let [x, y, _] = point.world;
            // Only the exact position can hit.
            let (column, diagonal) = (x as i32, (x + y) as i32);
            let slot = (column & 255 | (diagonal & 3) << 8) as usize;
            let entry = &mut self.0[slot];
            if entry.0 != [x, y] {
                *entry = ([x, y], code(light([x, y])));
            }
            entry.1
        });
        packet.pages[2] &= !PACKED;
        pack(packet, levels);
    }
}

pub(super) fn shade_objects(
    layers: &mut [WorldLayer],
    art: &GameArt,
    resources: &[SceneResource],
    units: &[SceneUnit],
    animation: usize,
    light: &dyn Fn([f64; 2]) -> f32,
) {
    let mut levels = FogFactors::default();
    for r in resources {
        if world_sprites::environment::present(art, *r) {
            world_sprites::environment::frames(art, *r, animation, &mut |f| {
                if let Some(f) = art.resident_frame(f) {
                    let slot = levels.index(r.id);
                    levels.resources.push(ResourceFactor {
                        body: frame_key(f),
                        shadow: None,
                        light: light(r.position),
                        next: levels.entries[slot].resource,
                    });
                    levels.entries[slot].resource = levels.resources.len();
                }
            });
            continue;
        }
        if let Some((body, shadow)) = world_sprites::resource_presentation_at(art, *r, animation) {
            let slot = levels.index(r.id);
            levels.resources.push(ResourceFactor {
                body: frame_key(body),
                shadow: shadow.map(frame_key),
                light: if r.kind == SceneResource::RALLY_FLAG {
                    1.0
                } else {
                    light(r.position)
                },
                next: levels.entries[slot].resource,
            });
            levels.entries[slot].resource = levels.resources.len();
        }
    }
    for u in units {
        // Owned units are already inside their own LOS. Remembered enemy
        // buildings use their last position and the same fog illumination.
        let mut factor = light(u.position);
        if let Some(side) = u.kind.building_side() {
            factor = 0.45;
            for y in 0..side as i32 {
                for x in 0..side as i32 {
                    factor = factor.max(light([
                        u.position[0] - side / 2.0 + f64::from(x) + 0.5,
                        u.position[1] - side / 2.0 + f64::from(y) + 0.5,
                    ]));
                }
            }
        }
        let slot = levels.index(u64::from(u.id.0));
        levels.entries[slot].unit = if u.visual.ghost() { 1.0 } else { factor };
    }
    for layer in layers {
        if let WorldLayer::Sprite(sprite, frame, _, id) = layer {
            let factor = levels.light(*id, *frame);
            for c in &mut sprite.color[..3] {
                *c *= factor;
            }
        }
    }
}

type FrameKey = (u32, [u32; 4]);
fn frame_key(frame: GameFrame) -> FrameKey {
    (frame.atlas.page, frame.atlas.uv.map(f32::to_bits))
}

// Reuse the existing non-generic integer-pair index rather than instantiating
// two BTreeMap implementations in WASM. Split IDs losslessly into two words.
// All storage is temporary and bounded by displayed resources + units. Each
// resource has one paired-frame record; duplicate IDs form a newest-first chain
// so frame-specific last writes retain their original precedence.
#[derive(Default)]
struct FogFactors {
    keys: crate::WorldKeyIndex,
    entries: Vec<Factor>,
    resources: Vec<ResourceFactor>,
}
struct Factor {
    unit: f32,
    resource: usize,
}
struct ResourceFactor {
    body: FrameKey,
    shadow: Option<FrameKey>,
    light: f32,
    next: usize,
}
fn id_key(id: u64) -> [i32; 2] {
    [id as i32, (id >> 32) as i32]
}
impl FogFactors {
    fn index(&mut self, id: u64) -> usize {
        let slot = self.keys.entry(id_key(id));
        if slot == self.entries.len() {
            self.entries.push(Factor {
                unit: 1.0,
                resource: 0,
            });
        }
        slot
    }
    fn light(&self, id: u64, frame: GameFrame) -> f32 {
        let Some(slot) = self.keys.get(id_key(id)) else {
            return 1.0;
        };
        let entry = &self.entries[slot];
        let key = frame_key(frame);
        let mut next = entry.resource;
        while next != 0 {
            let resource = &self.resources[next - 1];
            if resource.body == key || resource.shadow == Some(key) {
                return resource.light;
            }
            next = resource.next;
        }
        entry.unit
    }
}

pub(super) fn grid_sprites(
    layers: &[WorldLayer],
    camera: SceneCamera,
    light: &dyn Fn([f64; 2]) -> f32,
    depth_origin: f64,
) -> Vec<crate::web::Sprite> {
    game_grid::grid_sprites(
        &grid_lines(layers, camera, light),
        camera.viewport,
        depth_origin,
    )
}

pub(super) fn grid_lines(
    layers: &[WorldLayer],
    camera: SceneCamera,
    light: &dyn Fn([f64; 2]) -> f32,
) -> Vec<game_grid::GridLine> {
    game_grid::grid_lines(
        layers.iter().filter_map(|layer| match layer {
            WorldLayer::Surface(t)
                if t.points
                    .iter()
                    .any(|p| light([p.world[0], p.world[1]]) > 0.0) =>
            {
                Some(t)
            }
            _ => None,
        }),
        camera.zoom,
    )
}

#[path = "tests/fog/shading.rs"]
#[cfg(test)]
mod tests;
