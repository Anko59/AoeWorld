//! Lossless junction observations in the unused third layer rectangle.
//! Four 5-bit material codes per vertex (20 bits, exact in an f32); 31 means
//! no incident land observation. A code is the scene material itself, so the
//! shaders and the Canvas raster read it without a remap table.
use super::*;

pub(crate) const FULL: u32 = 1 << 30;
pub(crate) const EMPTY: u8 = 31;
pub(crate) const CODE_BITS: u32 = 5;
const CODE_MASK: u32 = (1 << CODE_BITS) - 1;
/// Codes per packet word and words per palette (12 observations at most).
const PER_WORD: usize = 4;
/// Palette entries: three corners, four observations each.
pub(crate) const PALETTE: usize = 12;
/// Every code a palette can name, including the empty one: sizes the weights.
pub(crate) const CODES: usize = 1 << CODE_BITS;

// Mud has no sheet of its own (it draws dirt), so it is observed as dirt.
fn code(material: u8) -> u8 {
    match material {
        9 => 2,
        // An unloaded cell (u8::MAX) is no observation.
        other => other.min(EMPTY),
    }
}

pub(crate) fn material(code: u8) -> u8 {
    code
}

pub(super) fn retain(triangle: &mut ProjectedSurfaceTriangle, cells: [[(u8, u16); 4]; 3]) {
    let packed = cells.map(|cells| {
        cells.iter().enumerate().fold(0_u32, |word, (slot, cell)| {
            word | u32::from(code(cell.0)) << (slot as u32 * CODE_BITS)
        })
    });
    let address = AtlasAddress {
        page: 0,
        uv: [packed[0] as f32, packed[1] as f32, packed[2] as f32, 0.0],
    };
    triangle.appearance |= FULL;
    triangle.texture_blend = Some([address; 2]);
}

pub(crate) fn packed(triangle: &ProjectedSurfaceTriangle) -> Option<[u32; 3]> {
    (triangle.appearance & FULL != 0)
        .then(|| {
            triangle
                .texture_blend
                .map(|addresses| [0, 1, 2].map(|i| addresses[1].uv[i] as u32))
        })
        .flatten()
}

/// A face's nonzero sheets, in the one global priority order. Missing sheets
/// have zero cumulative weight, so another face can omit them along an edge.
pub(crate) fn palette(packed: [u32; 3]) -> [u8; PALETTE] {
    let mut result = [EMPTY; PALETTE];
    let mut count = 0;
    for word in packed {
        for slot in 0..PER_WORD as u32 {
            let material = ((word >> (slot * CODE_BITS)) & CODE_MASK) as u8;
            if material != EMPTY && !result.contains(&material) {
                result[count] = material;
                count += 1;
            }
        }
    }
    result[..count].sort_unstable_by_key(|code| (rank(material(*code)), *code));
    result
}

/// Four 5-bit codes fill 20 of the 24 exact bits of an f32; three words hold
/// every possible land sheet. The third travels above the two mode bits of
/// the packet's mode word (see [`mode_word`]), so the packet does not grow.
pub(crate) fn palette_words(palette: [u8; PALETTE]) -> [f32; 3] {
    [0, 1, 2].map(|part| {
        (0..PER_WORD).fold(0_u32, |word, slot| {
            word | u32::from(palette[part * PER_WORD + slot]) << (slot as u32 * CODE_BITS)
        }) as f32
    })
}

/// The packet's mode (0 to 3) in its low two bits and the third palette word
/// above them. Both stay exact: at most 22 bits.
pub(crate) fn mode_word(mode: u32, third_palette: f32) -> f32 {
    (mode | (third_palette as u32) << 2) as f32
}

fn share(word: u32, material: u8) -> f32 {
    let (mut present, mut matching) = (0_u32, 0_u32);
    for slot in 0..PER_WORD as u32 {
        let cell = ((word >> (slot * CODE_BITS)) & CODE_MASK) as u8;
        present += u32::from(cell != EMPTY);
        matching += u32::from(cell == material);
    }
    ((matching * 255 + present / 2)
        .checked_div(present)
        .unwrap_or(0)) as f32
        / 255.0
}

pub(crate) fn weights(
    packed: [u32; 3],
    palette: [u8; PALETTE],
    barycentric: [f64; 3],
    noise: f32,
) -> [f32; CODES] {
    let mut result = [0.0; CODES];
    let water = (0..3)
        .map(|i| (share(packed[i], 10) + share(packed[i], 12)) * barycentric[i] as f32)
        .sum::<f32>();
    let (mut cumulative, mut previous) = (0.0, 0.0);
    for material in palette.into_iter().rev().filter(|m| *m != EMPTY) {
        cumulative += (0..3)
            .map(|i| share(packed[i], material) * barycentric[i] as f32)
            .sum::<f32>();
        let threshold = threshold(cumulative, water, noise);
        result[usize::from(material)] = threshold - previous;
        previous = threshold;
    }
    result
}
