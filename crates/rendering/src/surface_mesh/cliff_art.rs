//! Opaque rock interiors from the native cliff art, spread along the wall.
use super::*;

// The high mode bit marks an unresolved slope. Until texture resolution
// its unused primary rectangle stores the three rock-to-ground weights
// and lighting direction. Leave tint, floors and junctions to ground mixing.
const SLOPE: u8 = 128;

// The camera looks down the NW–SE diagonal. Exclude low banks and
// steps where only a single corner breaks the level of the slope.
pub(super) fn steep([nw, ne, se, sw]: [f64; 4]) -> bool {
    nw >= 3.0 && (nw - se >= 2.0 || (nw - se >= 1.0 && ne != sw))
}

impl ProjectedSurfaceTriangle {
    pub(super) fn mark_slope(&mut self, weights: [u8; 3], east: bool) {
        self.texture_mode |= SLOPE;
        let [a, b, c] = weights.map(f32::from);
        self.texture_uv = Some(AtlasAddress {
            page: 0,
            uv: [a, b, c, f32::from(u8::from(east))],
        });
    }

    pub(super) fn slope_weights(&self) -> Option<[u8; 3]> {
        let [a, b, c, _] = self.texture_uv?.uv;
        Some([a, b, c].map(|v| v as u8))
    }

    pub(crate) fn needs_cliff_art(&self) -> bool {
        if self.skirt() {
            self.tint == 13
        } else {
            self.texture_mode & SLOPE != 0
        }
    }
}

fn along_axis(face: &ProjectedSurfaceTriangle) -> usize {
    usize::from(if face.skirt() {
        face.order < 4
    } else {
        face.texture_uv.is_some_and(|a| a.uv[3] != 0.0)
    })
}

const DE_SPAN: i32 = 4;

pub(super) fn available(art: &GameArt) -> bool {
    art.scenery.cliff_faces.len() == 25
        || art
            .environment
            .get(264)
            .is_some_and(|c| !c.parts.is_empty())
}

fn native_variant(face: &ProjectedSurfaceTriangle) -> (usize, [f32; 4]) {
    // Opaque pixel bounds in n_cliff_default_x1.sld, inset from the
    // silhouette. Use separate banks for the two authored lighting directions.
    let parallel = along_axis(face);
    let variants = if parallel == 1 {
        [
            (4, [46.0, 51.0, 155.0, 142.0]),
            (5, [15.0, 73.0, 130.0, 159.0]),
            (16, [135.0, 17.0, 214.0, 115.0]),
            (17, [21.0, 45.0, 142.0, 114.0]),
        ]
    } else {
        [
            (1, [75.0, 73.0, 190.0, 159.0]),
            (2, [38.0, 51.0, 147.0, 142.0]),
            (15, [20.0, 48.0, 193.0, 133.0]),
            (18, [58.0, 32.0, 178.0, 101.0]),
        ]
    };
    let tile = if face.skirt() {
        face.tile
    } else {
        face.texture_tile
    };
    let along = tile[parallel].div_euclid(DE_SPAN) as u32;
    let across = tile[1 - parallel] as u32;
    let key = hash(along.wrapping_mul(0x9e37_79b9) ^ across.rotate_left(16));
    variants[key as usize % variants.len()]
}

/// The cliff sheet of the ground above a wall. DE draws the snow and the desert
/// cliff in the slots and outlines of the default one.
fn native_faces<'a>(face: &ProjectedSurfaceTriangle, art: &'a GameArt) -> &'a [GameFrame] {
    let ground = match face.material {
        7 => &art.scenery.cliff_grounds[0],
        3 | 21 => &art.scenery.cliff_grounds[1],
        _ => &art.scenery.cliff_faces,
    };
    if ground.is_empty() {
        &art.scenery.cliff_faces
    } else {
        ground
    }
}

fn native_crop(face: &ProjectedSurfaceTriangle, art: &GameArt) -> Option<AtlasAddress> {
    let (slot, [left, top, right, bottom]) = native_variant(face);
    let frame = art.resident_frame(*native_faces(face, art).get(slot)?)?;
    if !(right <= frame.size[0] && bottom <= frame.size[1]) {
        return None;
    }
    let parallel = along_axis(face);
    if !face.skirt() {
        // The native diamond spans 0..1 in both axes. Sample a half
        // frame per tile so its fractures stay visible at playing zoom.
        let mut address = frame.atlas;
        let width = (right - left) * 0.5;
        let phase = face.texture_tile[parallel].rem_euclid(2) as f32;
        address.uv[0] += address.uv[2] * (left + phase * width) / frame.size[0];
        address.uv[1] += address.uv[3] * top / frame.size[1];
        address.uv[2] *= width / frame.size[0];
        address.uv[3] *= (bottom - top) / frame.size[1];
        return Some(address);
    }
    let phase = face.tile[parallel].rem_euclid(DE_SPAN) as f32;
    let remaining = DE_SPAN as f32 - phase;
    // The phase leaves at least one tile. Use static clamp bounds so WASM
    // does not link float formatting for an invalid-bounds panic.
    let span = wall_span(face, parallel).clamp(1.0, DE_SPAN as f32);
    let span = if span > remaining { remaining } else { span };
    // South edges run from east to west within each quad.
    let start = if parallel == 1 {
        phase
    } else {
        DE_SPAN as f32 - phase - span
    };
    let width = (right - left) / DE_SPAN as f32;
    let origin = [(left + width * start) / frame.size[0], top / frame.size[1]];
    let extent = [width * span / frame.size[0], (bottom - top) / frame.size[1]];
    Some(texture_rect(frame.atlas, origin, extent))
}

// DDS frames cover several tiles. Take the local section of the resident
// sheet rather than repeating an entire frame over each rock face.
fn slope_ground(face: &ProjectedSurfaceTriangle, art: &GameArt) -> Option<AtlasAddress> {
    let (_, frames, topology) = appearance::terrain_group(art, face.material)?;
    let center = face.texture_tile.map(|n| f64::from(n) + 0.5);
    if let Some((index, local, scale)) = topology.and_then(|t| t.planar(center)) {
        let mut address = art.resident_frame(*frames.get(index)?)?.atlas;
        for axis in 0..2 {
            let width = scale[axis].min(1.0);
            let start = (local[axis] - width * 0.5).clamp(0.0, 1.0 - width);
            address.uv[axis] += address.uv[axis + 2] * start as f32;
            address.uv[axis + 2] *= width as f32;
        }
        return Some(address);
    }
    let frame = terrain_texture_frame(art, face.material, face.texture_tile)?;
    Some(art.resident_frame(frame)?.atlas)
}

pub(super) fn apply(face: &mut ProjectedSurfaceTriangle, art: &GameArt) -> bool {
    if !face.needs_cliff_art() {
        return false;
    }
    if !face.skirt() {
        // The rock crop only has one ground layer. Keep the shared
        // vertex blend wherever the slope meets another material.
        let mixed = face.mix != [0; 6] || face.appearance & mix::support::FULL != 0;
        let crop = art
            .environment
            .get(264)
            .and_then(|_| native_crop(face, art));
        let strengths = face.slope_weights();
        face.texture_mode &= !SLOPE;
        face.texture_uv = None;
        if mixed || strengths == Some([255; 3]) {
            return false;
        }
        let Some(address) = crop else { return false };
        let Some(ground) = slope_ground(face, art) else {
            return false;
        };
        paint(face, address);
        // Neutral landscape palette, with the ground as the second layer.
        face.mix = [0; 6];
        face.floor_strengths = strengths;
        face.appearance = 1 | (5 << 1);
        face.texture_blend = Some([ground; 2]);
        return true;
    }
    if !available(art) {
        return false;
    }
    if art.environment.get(264).is_some() {
        let Some(address) = native_crop(face, art) else {
            return false;
        };
        return paint(face, address);
    }
    let east = face.order < 4;
    let parallel = usize::from(east);
    let cell = face.tile.map(|n| n.div_euclid(3) as u32);
    let key = hash(cell[0] ^ cell[1].rotate_left(16));
    let group = if east {
        [4, 5, 16, 17, 24]
    } else {
        [1, 2, 18, 15, 19]
    };
    let slot = group[key as usize % group.len()];
    let frame = art.scenery.cliff_faces[slot];
    if frame.size.iter().any(|v| !v.is_finite() || *v < 8.0) {
        return false;
    }
    // Pixel rectangles have two texels of margin inside the maximal fully
    // opaque interiors: preserve fractures/highlights, exclude silhouette holes.
    let [left, top, width, height] = match slot {
        1 => [62.0, 39.0, 139.0, 70.0],
        2 => [64.0, 41.0, 135.0, 71.0],
        4 => [61.0, 45.0, 164.0, 54.0],
        5 => [57.0, 42.0, 166.0, 57.0],
        15 => [89.0, 35.0, 134.0, 85.0],
        16 => [100.0, 42.0, 123.0, 55.0],
        17 => [56.0, 45.0, 168.0, 55.0],
        18 => [105.0, 43.0, 136.0, 56.0],
        19 => [57.0, 41.0, 152.0, 58.0],
        _ => [54.0, 48.0, 172.0, 44.0],
    };
    let span = wall_span(face, parallel).clamp(1.0, 3.0);
    let phase = (face.tile[parallel].rem_euclid(3) as f32).min(3.0 - span);
    let origin = [
        (left + width * phase / 3.0) / frame.size[0],
        top / frame.size[1],
    ];
    let extent = [width * span / 3.0 / frame.size[0], height / frame.size[1]];
    paint(face, texture_rect(frame.atlas, origin, extent))
}

fn wall_span(face: &ProjectedSurfaceTriangle, axis: usize) -> f32 {
    let extent = face.points.iter().map(|p| p.world[axis]);
    let lo = extent.clone().fold(f64::INFINITY, f64::min);
    let hi = extent.fold(f64::NEG_INFINITY, f64::max);
    (hi - lo).round() as f32
}

fn texture_rect(mut address: AtlasAddress, origin: [f32; 2], extent: [f32; 2]) -> AtlasAddress {
    // Existing rectangular modes sample 0.3..0.7. Express the selected source
    // region through that mapping without changing the shared packet or shader.
    for axis in 0..2 {
        address.uv[axis] += address.uv[axis + 2] * (origin[axis] - 0.75 * extent[axis]);
        address.uv[axis + 2] *= extent[axis] / 0.4;
    }
    address
}

fn paint(face: &mut ProjectedSurfaceTriangle, address: AtlasAddress) -> bool {
    face.texture_uv = Some(address);
    face.texture_blend = None;
    face.texture_materials = None;
    face.appearance = 0;
    face.tint = 0;
    true
}

pub(super) fn hash(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^ (value >> 16)
}

/// The prepared mesh is already view-culled; request only its native cliff cells.
pub fn scene_cliff_native_frames(art: &GameArt, faces: &[ProjectedSurfaceTriangle]) -> Vec<u32> {
    if art.environment.get(264).is_none() {
        return Vec::new();
    }
    #[cfg(feature = "frame-bench")]
    crate::frame_cost::add(crate::frame_cost::Counter::CliffFaces, faces.len());
    let mut out = std::collections::BTreeSet::new();
    for face in faces.iter().filter(|f| f.needs_cliff_art()) {
        if let Some(frame) = native_faces(face, art).get(native_variant(face).0)
            && frame.stream != 0
        {
            out.insert(frame.stream);
        }
    }
    out.into_iter().collect()
}
