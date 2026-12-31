//! Neutral shore palette 6, with a marker in the otherwise unused floor
//! strength. The third rectangle carries nine controls plus the field margin.
use super::*;

pub(crate) const COAST: u32 = 13 | (1 << 4);

/// A negative height in a tiled first address marks an overlay. Its
/// page stays valid. Tiled colour addresses come from the directory.
pub(crate) fn overlay(face: &ProjectedSurfaceTriangle) -> Option<[f32; 4]> {
    let uv = face.texture_uv?.uv;
    (face.mode() == directory::TILED && uv[3] < 0.0).then(|| [uv[0], uv[1], uv[2], -uv[3]])
}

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
    let substrate = stencil.page & (1 << 17) != 0;
    stencil.page &= (1 << 17) - 1;
    let mut masks = (-1.0 - stencil.uv[3]) as u32;
    let dry = if appearance::is_farm_field(face.material) {
        masks = (masks & 511) | (face.appearance & 511) << 9;
        face.material
    } else {
        masks |= (stencil.page >> 8) << 18;
        stencil.page as u8
    };
    // Group 12 is the generic grass fallback, never a water sheet.
    if sheets.sheet(10).is_none_or(|(group, _, _)| group == 12) {
        return false;
    }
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
    if substrate {
        // The ordinary two-sheet shoreline repurposes the ecological palette
        // and floor weights for water. The spline already supplies that layer.
        if vegetative(face.material)
            && face.appearance & support::FULL == 0
            && let Some([base, middle, 10 | 12]) = face.texture_materials
            && base == middle
        {
            face.texture_materials = Some([base; 3]);
            face.mix = [0; 6];
        }
        // Keep the original three sheets, junction words, forest weights,
        // palette and road. Only the wet part is replaced in the fragment.
        appearance::apply_land(face, sheets, planar);
        if let Some(address) = &mut face.texture_uv {
            let wet_masks = (masks & 511) | (masks >> 18) << 9;
            stencil.uv[3] = -((wet_masks + 1) as f32);
            address.uv = stencil.uv;
        }
        return true;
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
