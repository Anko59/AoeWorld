//! Coverage and depth are separate fields on the same tile-centred lattice.
//! A separable 1:3:1 low pass followed by a quadratic B-spline rounds bends
//! over several tiles. Neighbours share two control columns (or rows), so
//! both the value and the slope agree, including at a chunk boundary.
use super::*;

// A thin channel has no full 2x2 block. Keep a strong wet control along its
// spine so smoothing a bend cannot cut off a one-tile stream.
fn control(samples: &[[u8; 5]; 5], x: usize, y: usize) -> u8 {
    let mut wet = 0;
    let mut depth = 0;
    for (dy, wy) in [1, 3, 1].into_iter().enumerate() {
        for (dx, wx) in [1, 3, 1].into_iter().enumerate() {
            let code = samples[y + dy][x + dx];
            wet += wx * wy * u16::from(code > 0);
            depth += wx * wy * u16::from(code.saturating_sub(1));
        }
    }
    let narrow = samples[y + 1][x + 1] != 0
        && !(y..=y + 1).any(|j| {
            (x..=x + 1).any(|i| {
                samples[j][i] > 0
                    && samples[j][i + 1] > 0
                    && samples[j + 1][i] > 0
                    && samples[j + 1][i + 1] > 0
            })
        });
    let wet = if narrow { 15 } else { (wet * 15 + 12) / 25 };
    (wet | ((depth * 15 + 25) / 50) << 4) as u8
}

fn rows(cells: &[Option<CellSample>], grid: CellGrid, [x, y]: [i32; 2]) -> Option<AtlasAddress> {
    let mut samples = [[0; 5]; 5];
    // Three 3x3 masks keep lilies, pale sand and inland ground distinct.
    // The local field margin replaces the inland mask on planted tiles.
    let mut ford = 0_u32;
    let mut sand = 0_u32;
    let mut land = 0_u32;
    let mut dry = 2_u8;
    let mut substrate = false;
    let mut lo = u8::MAX;
    let mut hi = 0;
    for (j, row) in samples.iter_mut().enumerate() {
        for (i, code) in row.iter_mut().enumerate() {
            let at = [x.checked_add(i as i32 - 2)?, y.checked_add(j as i32 - 2)?];
            let sample = grid_neighbor(cells, grid, at)?;
            if (i, j) == (2, 2)
                && !appearance::water_material(sample.material)
                && !appearance::is_farm_field(sample.material)
            {
                // Keep the entire inland mix, including dry grass, canopy, and
                // road substrate. Foundations without ecology use the sand mask.
                substrate = sample.appearance.is_some() || !matches!(sample.material, 2 | 3);
            }
            if (1..=3).contains(&i) && (1..=3).contains(&j) {
                let bit = 1 << (3 * (j - 1) + i - 1);
                match sample.material {
                    12 => ford |= bit,
                    3 => sand |= bit,
                    m @ (0 | 1 | 6 | 13..=16 | 20..=23) => {
                        land |= bit;
                        if dry == 2 || (i == 2 && j == 2) {
                            dry = mix::ground(sample).map_or(if m == 6 { 0 } else { m }, |v| v.0);
                        }
                    }
                    _ => {}
                }
            }
            *code = match sample.material {
                10 | 12 => 1,
                5 => 2,
                11 => 3,
                _ if sample.surface.water == 0 => 0,
                _ => return None,
            };
            lo = lo.min(*code);
            hi = hi.max(*code);
        }
    }
    if lo == hi && ford == 0 {
        return None;
    }
    // Keep the entire sand-to-grass transition under one mask. A dry
    // tile in the second ring can still have both materials at its edge.
    // Leave pure inland and interior crops on the original shader path.
    if samples[2][2] == 0
        && samples[1..4].iter().all(|r| r[1..4] == [0; 3])
        && ((land | sand) == 0 || land == 511 || sand == 511)
    {
        return None;
    }
    // Water beyond the wet apron never reads an arbitrary inland neighbour.
    if samples[2][2] != 0 {
        dry = 2;
    }
    let [a, b, c] = [0, 1, 2]
        .map(|j| super::super::landscape::pack_floors([0, 1, 2].map(|i| control(&samples, i, j))));
    Some(AtlasAddress {
        page: u32::from(dry) | sand << 8 | (u32::from(substrate) << 17),
        uv: [a, b, c, -1.0 - (ford | land << 9) as f32],
    })
}

pub(super) fn assign(
    faces: &mut [ProjectedSurfaceTriangle],
    cells: &[Option<CellSample>],
    grid: CellGrid,
) {
    if grid.size != 1
        || !cells
            .iter()
            .flatten()
            .any(|c| appearance::water_material(c.sample.material))
    {
        return;
    }
    let mut last = None;
    for face in faces {
        if face.skirt() || !face.pickable() || face.tint > 3 {
            continue;
        }
        let tile = face.texture_tile;
        if last.is_none_or(|(key, _)| key != tile) {
            last = Some((tile, rows(cells, grid, tile)));
        }
        if let Some((_, Some(stencil))) = last {
            // Before art resolution only a junction uses the blend addresses,
            // with two identical copies. Retain its second copy for fallback.
            face.texture_blend.get_or_insert([stencil; 2])[0] = stencil;
        }
    }
}
