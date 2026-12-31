//! Terrain and object sprites: bounded pixel-quadrant box samples.
//! Terrain retains nearest coverage; sprites take the average coverage.
use super::*;
use crate::web::Sprite;

pub(super) fn gradients(plane: &RasterPlane, uv: [[f64; 2]; 3]) -> [[f64; 2]; 2] {
    [plane.x, plane.y].map(|weights| {
        std::array::from_fn(|axis| {
            (uv[0][axis] - uv[2][axis]) * weights[0] + (uv[1][axis] - uv[2][axis]) * weights[1]
        })
    })
}

pub(super) fn offsets(
    address: crate::AtlasAddress,
    gradient: [[f64; 2]; 2],
) -> Option<[[f64; 2]; 4]> {
    let side = f64::from(GAME_ATLAS_SIDE);
    let extent = [address.uv[2], address.uv[3]].map(|v| (f64::from(v) * side - 1.0).max(0.0));
    let footprint = gradient
        .iter()
        .map(|g| (g[0] * extent[0]).powi(2) + (g[1] * extent[1]).powi(2))
        .fold(0.0_f64, f64::max);
    if address.uv.iter().any(|v| !v.is_finite())
        || gradient.iter().flatten().any(|v| !v.is_finite())
        || !footprint.is_finite()
        || footprint <= 1.5625
    {
        return None;
    }
    Some(
        [[-0.25, -0.25], [-0.25, 0.25], [0.25, -0.25], [0.25, 0.25]].map(|[sx, sy]| {
            std::array::from_fn(|axis| sx * gradient[0][axis] + sy * gradient[1][axis])
        }),
    )
}

pub(super) fn sample(
    atlas: &(impl Pixels + ?Sized),
    address: crate::AtlasAddress,
    local: [f64; 2],
    offsets: Option<[[f64; 2]; 4]>,
) -> [u8; 4] {
    let center = sample_terrain_atlas(atlas, address, local);
    let Some(offsets) = offsets else {
        return center;
    };
    if local.iter().any(|v| !v.is_finite()) {
        return center;
    }
    let mut sums = [0_u32; 4];
    for offset in offsets {
        let uv = std::array::from_fn(|axis| (local[axis] + offset[axis]).clamp(0.0, 1.0));
        let tap = sample_terrain_atlas(atlas, address, uv);
        for channel in 0..3 {
            sums[channel] += u32::from(tap[channel]) * u32::from(tap[3]);
        }
        sums[3] += u32::from(tap[3]);
    }
    if sums[3] == 0 {
        return center;
    }
    let mut result = center;
    for channel in 0..3 {
        result[channel] = ((sums[channel] + sums[3] / 2) / sums[3]) as u8;
    }
    result
}

/// Object sprites minified below one and a quarter texel: the tap offsets of
/// the same bounded box kernel, from the uv step per screen pixel. The quad
/// is axis aligned, so the offsets are constant across the sprite.
pub(super) fn sprite_offsets(uv: [f32; 4], size: [f64; 2]) -> Option<[[f64; 2]; 4]> {
    let side = f64::from(GAME_ATLAS_SIDE);
    let gradient = [f64::from(uv[2]) / size[0], f64::from(uv[3]) / size[1]];
    let footprint = (gradient[0] * side)
        .powi(2)
        .max((gradient[1] * side).powi(2));
    if uv.map(f64::from).iter().any(|value| !value.is_finite())
        || gradient.iter().any(|value| !value.is_finite())
        || !footprint.is_finite()
        || footprint <= 1.5625
    {
        return None;
    }
    Some(
        [[-0.25, -0.25], [-0.25, 0.25], [0.25, -0.25], [0.25, 0.25]]
            .map(|[sx, sy]| [sx * gradient[0], sy * gradient[1]]),
    )
}

/// One minified sprite texel: the premultiplied box average of the four
/// taps, clamped into the sprite's own atlas rectangle (the uv span may be
/// negative for mirrored sprites, so order the corners). Transparent taps
/// contribute no colour; a fully transparent footprint keeps `center`.
pub(super) fn sprite_sample(
    atlas: &(impl Pixels + ?Sized),
    sprite: Sprite,
    uv: [f32; 4],
    texture: [f64; 2],
    offsets: &[[f64; 2]; 4],
    center: [u8; 4],
) -> [u8; 4] {
    let side = f64::from(GAME_ATLAS_SIDE);
    let rect = uv.map(f64::from);
    let mut lo = [0.0; 2];
    let mut hi = [0.0; 2];
    for axis in 0..2 {
        let start = rect[axis] * side;
        let end = (rect[axis] + rect[axis + 2]) * side;
        lo[axis] = start.min(end) + 0.5;
        hi[axis] = start.max(end) - 0.5;
    }
    let mut sums = [0_u32; 4];
    for offset in offsets {
        let point: [f64; 2] = std::array::from_fn(|axis| {
            aoe_core::clamp_f64(
                texture[axis] * side + offset[axis] * side,
                lo[axis],
                hi[axis],
            )
        });
        let tap = owner_sample(atlas, sprite, point[0], point[1]);
        for channel in 0..3 {
            sums[channel] += u32::from(tap[channel]) * u32::from(tap[3]);
        }
        sums[3] += u32::from(tap[3]);
    }
    if sums[3] == 0 {
        return center;
    }
    std::array::from_fn(|channel| {
        if channel < 3 {
            (f64::from(sums[channel]) / f64::from(sums[3]) + 0.5).floor() as u8
        } else {
            (f64::from(sums[3]) / 4.0 + 0.5).floor() as u8
        }
    })
}

#[path = "filter/tests.rs"]
#[cfg(test)]
mod tests;

/// Recolour only imported player-mask pixels, before the box kernel.
pub(super) fn owner_sample(
    atlas: &(impl Pixels + ?Sized),
    sprite: Sprite,
    x: f64,
    y: f64,
) -> [u8; 4] {
    let base = sample_atlas(atlas, sprite.pages[0], x, y);
    if sprite.pages[3] & Sprite::PLAYER_MASK == 0 {
        return base;
    }
    let mask = sample_atlas(atlas, crate::atlas_mask_page(sprite.pages[0]), x, y);
    let colour = std::array::from_fn(|i| (sprite.terrain_blend[1][i] * 255.0).round() as u8);
    crate::player::player_texel(base, mask, colour)
}

// Share the channel kernel across sprite multiplication and terrain tinting.
// Keep separate f32 multiply/add operations; do not fuse them or change rounding.
#[inline(never)]
pub(super) fn transform_sample(
    mut source: [u8; 4],
    multiply: [f32; 4],
    offset: [f32; 4],
) -> [u8; 4] {
    for channel in 0..4 {
        // Saturating casts clamp out-of-range values and map NaN to zero.
        source[channel] =
            (f32::from(source[channel]) * multiply[channel] + offset[channel]).round() as u8;
    }
    source
}

/// Footprint wear darkens the sampled ground exactly as the GPU shaders do.
pub(super) fn wear_sample(texel: [u8; 4], wear: u8) -> [u8; 4] {
    if wear == 0 {
        return texel;
    }
    let strength = f32::from(wear) / f32::from(crate::surface_mesh::WEAR_LEVELS);
    let [red, green, blue] = crate::surface_mesh::WEAR_DARKEN;
    transform_sample(
        texel,
        [
            1.0 - red * strength,
            1.0 - green * strength,
            1.0 - blue * strength,
            1.0,
        ],
        [0.0; 4],
    )
}

/// Same tile-space metric as the two fragment shaders. The caller supplies
/// the diamond UV before any native frame or mip transform.
pub(super) fn road_cover(bits: u32, [u, v]: [f64; 2], tile: [i32; 2]) -> (f64, f64) {
    // Same 16-tile phase and coefficients as both GPU programs.
    let x = (f64::from(tile[0] & 15) + u + v - 0.5) / 16.0;
    let y = (f64::from(tile[1] & 15) + v - u + 0.5) / 16.0;
    let wave = |a: f64, b: f64| ((a * x + b * y).rem_euclid(1.0) - 0.5).abs();
    let verge = wave(59.0, 21.0) + 0.6 * wave(-35.0, 69.0) + 0.4 * wave(29.0, -51.0);
    road_band(bits, [u, v], verge)
}

pub(super) fn road_band(bits: u32, [u, v]: [f64; 2], verge: f64) -> (f64, f64) {
    let (x, y) = (u + v - 1.0, v - u);
    let (sx, sy) = (u32::from(x < 0.0), u32::from(y < 0.0));
    let centre = bits & 1 != 0;
    let mut d = if centre { (x * x + y * y).sqrt() } else { 1.0 };
    if bits & (2 << sx) != 0 {
        d = d.min(y.abs());
    }
    if bits & (8 << sy) != 0 {
        d = d.min(x.abs());
    }
    // Project onto the two diagonals. The sign of the projection
    // selects the outgoing half, even when the band crosses a tile axis.
    let scale = std::f64::consts::FRAC_1_SQRT_2;
    if centre {
        if bits & (if x + y < 0.0 { 256 } else { 32 }) != 0 {
            d = d.min(scale * (x - y).abs());
        }
        if bits & (if x - y < 0.0 { 64 } else { 128 }) != 0 {
            d = d.min(scale * (x + y).abs());
        }
    } else if bits & (32 << (sx + 2 * sy)) != 0 {
        d = scale * (1.0 - x.abs() - y.abs());
    }
    let square = bits & 31 == 31;
    if square {
        d = d.min(x.hypot(y) - 0.14);
    }
    let fade = |t: f64| {
        let t = t.clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    };
    let cover = fade((d + 0.095 * verge * verge - 0.255) / 0.095);
    let rut = if square {
        0.0
    } else {
        0.21 * fade(((d - 0.14).abs() - 0.012) / 0.05)
    };
    (cover, rut)
}

pub(super) fn paint_road(
    atlas: &(impl Pixels + ?Sized),
    sheet: crate::surface_mesh::directory::Sheet,
    face: &crate::surface_mesh::ProjectedSurfaceTriangle,
    uv: [f64; 2],
    ground: [u8; 4],
) -> [u8; 4] {
    let (cover, rut) = road_cover(u32::from(face.road()), uv, face.texture_tile);
    if cover == 0.0 {
        return ground;
    }
    let (frame, local, _) = sheet.sample(atlas.directory(), face.texture_tile, uv, [[0.0; 2]; 2]);
    let road = wear_sample(sample(atlas, frame, local, None), face.wear());
    std::array::from_fn(|i| {
        let paving = f64::from(road[i]) * if i == 3 { 1.0 } else { 1.0 - rut };
        (paving * cover + f64::from(ground[i]) * (1.0 - cover)).round() as u8
    })
}

#[inline(never)]
pub(super) fn sample_terrain_atlas(
    atlas: &(impl Pixels + ?Sized),
    address: crate::AtlasAddress,
    local: [f64; 2],
) -> [u8; 4] {
    let rect = address.uv;
    let side = f64::from(GAME_ATLAS_SIDE);
    // Preserve the reference add/multiply order at texel boundaries.
    let sample = |local: [f64; 2]| {
        sample_atlas(
            atlas,
            address.page,
            (f64::from(rect[0]) * side + 0.5)
                + local[0] * (f64::from(rect[2]) * side - 1.0).max(0.0),
            (f64::from(rect[1]) * side + 0.5)
                + local[1] * (f64::from(rect[3]) * side - 1.0).max(0.0),
        )
    };
    let center = sample(local);
    let distance = (local[0] - 0.5).abs() + (local[1] - 0.5).abs();
    let extent = f64::from(rect[2].min(rect[3])) * side;
    let diamond = ((f64::from(rect[2]) - 2.0 * f64::from(rect[3])) * side + 1.0).abs() <= 1.0;
    // The mesh owns coverage. Only repair the native diamond's one-texel
    // staircase; retain transparency elsewhere and leave object alpha alone.
    if center[3] == 0
        && diamond
        && rect.iter().all(|v| v.is_finite())
        && extent > 2.0
        && (0.47..=0.50001).contains(&distance)
    {
        sample(local.map(|v| v + (0.5 - v) * (2.0 / extent)))
    } else {
        center
    }
}
