//! Shared compact appearance packet and byte-rounding reference kernel.
use crate::SceneTerrainAppearance;

#[cfg(test)]
#[path = "tests/landscape_parity.rs"]
pub(crate) mod parity;

pub(crate) fn pack(value: Option<SceneTerrainAppearance>) -> u32 {
    value.map_or(0, |v| {
        1 | (u32::from(v.palette.min(5)) << 1)
            | (u32::from(v.floor_strength.min(1000)) << 4)
            | (u32::from(v.canopy_strength.min(1000)) << 14)
            | (u32::from(v.exposure.min(2)) << 24)
            | (u32::from(v.height_band.min(4)) << 26)
    })
}

/// Packet variant flag; metadata bits0..28 retain their original meaning.
pub(crate) const INTERPOLATED_FLOOR: u32 = 1 << 29;

/// Mixed faces with an authored ice sheet, separate from soft snow ground.
pub(crate) const NATIVE_ICE: u32 = 1 << 31;

pub(crate) fn quantized_floor(value: u16) -> u8 {
    ((u32::from(value.min(1000)) * 255 + 500) / 1000) as u8
}

/// Numeric integer conversion (NOT bitcast): every 24-bit value is exact in f32.
pub(crate) fn pack_floors(values: [u8; 3]) -> f32 {
    let [a, b, c] = values.map(u32::from);
    (a | (b << 8) | (c << 16)) as f32
}

pub(crate) fn interpolated_floor_weights(
    values: Option<[f32; 3]>,
    word: u32,
    barycentric: [f64; 3],
) -> [f32; 3] {
    let Some(values) = values else {
        return floor_weights(word);
    };
    let mut floor = values[0] * barycentric[0] as f32
        + values[1] * barycentric[1] as f32
        + values[2] * barycentric[2] as f32;
    // Reserved neutral palette 6 reuses endpoints for shallow shore coverage.
    if (word >> 1) & 7 == 6 {
        floor = ((floor - 0.5) * 4.0 + 0.5).clamp(0.0, 1.0);
    }
    [1.0 - floor, floor, 0.0]
}

pub(crate) fn floor_weights(word: u32) -> [f32; 3] {
    let floor = ((word >> 4) & 1023).min(1000) as f32 / 1000.0;
    [1.0 - floor, floor, 0.0]
}

/// Vegetative-only transform. Procedural rock/snow/ice/water keep their exact
/// existing kernels. Integer packet decoding and one byte rounding match GPUs.
pub(crate) fn texel(samples: [[u8; 4]; 3], weights: [f32; 3], tint: u8, word: u32) -> [u8; 4] {
    blend(
        samples.map(|sample| sample.map(f32::from)),
        weights,
        tint,
        word,
    )
}

/// The same kernel over unrounded layer colours (mixed procedural ground).
pub(crate) fn blend(samples: [[f32; 4]; 3], weights: [f32; 3], tint: u8, word: u32) -> [u8; 4] {
    let palette = ((word >> 1) & 7).min(5) as usize;
    let scales = [
        [990, 1000, 970],
        [950, 1000, 980],
        [940, 1000, 930],
        [1040, 980, 880],
        [1030, 1000, 900],
        [1000, 1000, 1000],
    ];
    let canopy = ((word >> 14) & 1023).min(1000) as f32 / 1000.0;
    let shade = match tint {
        1 => 0.92,
        2 => 0.78,
        3 => 0.72,
        _ => 1.0,
    };
    let mut result = [0; 4];
    for c in 0..4 {
        let mut value =
            samples[0][c] * weights[0] + samples[1][c] * weights[1] + samples[2][c] * weights[2];
        if c < 3 {
            value *= shade * (scales[palette][c] as f32 / 1000.0) * (1.0 - 0.12 * canopy);
        }
        // The saturating cast already clamps finite overflow and infinities,
        // and maps NaN to zero; retain the sole rounding before conversion.
        result[c] = value.round() as u8;
    }
    result
}

// A continuous signal with a broad bend and shorter ripples. Wrap before
// conversion so even distant tiles retain their subpixel precision.
pub(crate) fn margin(tile: [i32; 2], inside: [f32; 2]) -> f32 {
    let [x, y] = [0, 1].map(|i| ((tile[i] & 31) as f32 + inside[i]) / 32.0);
    let wave = |a: f32, b: f32| ((x * a + y * b).rem_euclid(1.0) - 0.5).abs() - 0.25;
    wave(11.0, -17.0) + 0.6 * wave(43.0, 29.0) + 0.4 * wave(-91.0, 137.0)
}

pub(crate) fn soil(word: u32, position: [f32; 2], ripple: f32) -> f32 {
    let [x, y] = position;
    let side = ((word >> 8) & 63) as f32;
    let distances = [x, side - x, y, side - y];
    let d = distances
        .into_iter()
        .enumerate()
        .filter(|(i, _)| word & (16 << i) != 0)
        .map(|(_, d)| d)
        .fold(1.0, f32::min);
    let t = (d / (0.18 + 0.30 * ripple)).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Only ecological palettes carry linked canopy and litter. Neutral
/// materials, independent strengths and hand-authored slopes keep their tint.
pub(crate) fn woodland(word: u32) -> bool {
    (word & 15) < 11 && ((word >> 4) & 1023) == ((word >> 14) & 1023)
}

pub(crate) fn forest(word: u32, bed: f32, ripple: f32) -> (u32, f32) {
    let bed = bed + 1.8 * ripple * bed * (1.0 - bed);
    (
        (word & !(1023 << 14)) | ((bed * 1000.0).round() as u32) << 14,
        bed,
    )
}

pub(crate) fn border(
    mut word: u32,
    weights: [f32; 3],
    interpolated: bool,
    tile: [i32; 2],
    inside: [f64; 2],
    position: [f64; 2],
) -> (u32, [f32; 3]) {
    let ripple = || margin(tile, inside.map(|v| v as f32));
    let mut bed = weights[1];
    match word & 15 {
        15 => bed = soil(word, position.map(|v| v as f32), ripple()),
        _ if interpolated && woodland(word) => (word, bed) = forest(word, bed, ripple()),
        _ => return (word, weights),
    }
    (word, [1.0 - bed, bed, 0.0])
}
