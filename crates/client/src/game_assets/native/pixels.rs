//! Exact colour/owner composition into bounded, guttered upload tiles.
use super::*;
use aoe_assets::catalog::packing::residency::{COLUMN, GUTTER, ROW, tile_size};

pub(super) fn compose(
    planes: &[Vec<u8>; 3],
    p: Placement,
    owned: bool,
    team: [u8; 3],
) -> Result<([Vec<u8>; 2], bool), JsValue> {
    let size = [p.width, p.height];
    let padded = tile_size(size).map_err(error)?;
    let expected = usize::from(p.width) * usize::from(p.height) * 4;
    if planes.iter().any(|plane| plane.len() != expected)
        || p.x % COLUMN != GUTTER
        || p.y % ROW != GUTTER
        || u32::from(p.x - GUTTER) + u32::from(padded[0]) > GAME_ATLAS_SIDE
        || u32::from(p.y - GUTTER) + u32::from(padded[1]) > GAME_ATLAS_SIDE
    {
        return Err(error("Invalid native upload planes"));
    }
    let [width, height] = padded.map(usize::from);
    let mut output = [vec![0; width * height * 4], vec![0; width * height * 4]];
    if p.x == GUTTER && p.y == GUTTER {
        output[0][..4].copy_from_slice(&[255; 4]);
    }
    let [base, ramp, shadow] = planes.each_ref().map(|p| p.as_chunks::<4>().0);
    let [colour, mask] = &mut output;
    let colour = colour.as_chunks_mut::<4>().0;
    let mask = mask.as_chunks_mut::<4>().0;
    let mut shadows = 0u8;
    let run = usize::from(p.width);
    for row in 0..usize::from(p.height) {
        let start = (row + usize::from(GUTTER)) * width + usize::from(GUTTER);
        let colour = &mut colour[start..][..run];
        let mask = &mut mask[start..][..run];
        let base = &base[row * run..][..run];
        let ramp = &ramp[row * run..][..run];
        let shadow = &shadow[row * run..][..run];
        for i in 0..run {
            let rgba = base[i];
            let [shade, _, _, weight] = ramp[i];
            let alpha = shadow[i][3];
            shadows |= alpha;
            if owned {
                // Both layers use the same address. Preserve coverage before
                // the owner tint, even underneath partly transparent colour.
                mask[i] = [shade, weight, rgba[3], alpha];
                let over = u32::from(weight) * 255;
                let under = u32::from(rgba[3]) * (255 - u32::from(weight));
                colour[i] = [
                    rgba[0],
                    rgba[1],
                    rgba[2],
                    ((over + under + 127) / 255) as u8,
                ];
            } else {
                mask[i][3] = alpha;
                colour[i] = if weight == 0 {
                    rgba
                } else {
                    aoe_assets::pack::blend_player(rgba, shade, weight, team)
                };
            }
        }
    }
    Ok((output, shadows != 0))
}
