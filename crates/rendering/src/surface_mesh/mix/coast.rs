//! Neutral shore palette 6, with a marker in the otherwise unused floor
//! strength. The third rectangle carries nine controls plus the field margin.
use super::*;

pub(crate) const COAST: u32 = 13 | (1 << 4);

pub(in crate::surface_mesh) fn texture(
    face: &mut ProjectedSurfaceTriangle,
    sheets: &Palette<'_>,
    planar: bool,
) -> bool {
    let Some([mut stencil, backup]) = face.texture_blend else {
        return false;
    };
    if stencil.uv[3] >= 0.0 {
        return false;
    }
    face.texture_blend = (face.appearance & support::FULL != 0).then_some([backup; 2]);
    if !planar {
        return false;
    }
    let mut masks = (-1.0 - stencil.uv[3]) as u32;
    let dry = if appearance::is_farm_field(face.material) {
        masks = (masks & 511) | (face.appearance & 511) << 9;
        face.material
    } else {
        masks |= (stencil.page >> 8) << 18;
        stencil.page as u8
    };
    let frame = |material| sheets.address(material, face.texture_tile);
    let (Some(a), Some(b), Some(_), Some(_), Some(_)) =
        (frame(dry), frame(10), frame(2), frame(5), frame(11))
    else {
        return false;
    };
    if masks & 511 != 0 && frame(12).is_none() {
        return false;
    }
    if masks >> 18 != 0 && frame(3).is_none() {
        return false;
    }
    // The low 24 bits are exact as a float. The top three replace
    // the unused third sheet id in a coast packet.
    stencil.uv[3] = (masks & 0x00ff_ffff) as f32;
    stencil.page = masks >> 24;
    face.texture_materials = Some([dry, 10, 5]);
    face.texture_uv = Some(a);
    face.texture_blend = Some([b, stencil]);
    face.floor_strengths = None;
    face.mix = [0; 6];
    face.appearance = COAST;
    true
}

fn basis(t: f32) -> [f32; 3] {
    [
        0.5 * (1.0 - t) * (1.0 - t),
        0.5 + t * (1.0 - t),
        0.5 * t * t,
    ]
}

pub(crate) fn profile(rows: [f32; 4], position: [f32; 2]) -> [f32; 2] {
    let [x, y] = position.map(basis);
    let mut wet = 0.0;
    let mut depth = 0.0;
    for (j, v) in y.into_iter().enumerate() {
        for (i, u) in x.into_iter().enumerate() {
            let code = (rows[j] as u32 >> (8 * i)) & 255;
            wet += v * u * (code & 15) as f32;
            depth += v * u * (code >> 4) as f32;
        }
    }
    [wet / 15.0, depth / 15.0]
}

pub(crate) fn mask(word: u32, position: [f32; 2]) -> f32 {
    let [x, y] = position.map(basis);
    let mut weight = 0.0;
    for (j, v) in y.into_iter().enumerate() {
        for (i, u) in x.into_iter().enumerate() {
            if word & (1 << (j * 3 + i)) != 0 {
                weight += u * v;
            }
        }
    }
    weight
}
